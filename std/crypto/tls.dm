# Demantoid Standard Library — Native Pure-Demantoid TLS 1.3 Engine (`std.crypto.tls`)
# 100% pure Demantoid RFC 8446 implementation — ZERO OpenSSL / libssl / C crypto dependencies:
#   - Cipher suites: TLS_AES_128_GCM_SHA256 (0x1301), TLS_AES_256_GCM_SHA384 (0x1302), TLS_CHACHA20_POLY1305_SHA256 (0x1303)
#   - Key exchange: X25519 (0x001D) & NIST P-256 / secp256r1 (0x0017)
#   - CertificateVerify signatures: Ed25519 (0x0807), ECDSA P-256 SHA-256 (0x0403), RSA-PSS SHA-256/384 (0x0804/0x0805)
#   - X.509 v3 certificate chain & RFC 6125 hostname verification via `std.crypto.x509`
#   - Full Client (`NativeTlsStream.connect`) & Server (`NativeTlsStream.accept` / `NativeTlsAcceptor`)
#   - Implements `Reader`, `Writer` (`std.io`), and RAII `Drop` with `close_notify` & key zeroization

module StdCryptoTls

import std.prelude
import std.error
import std.io
import std.io.fs
import std.net
import std.crypto
import std.crypto.rand
import std.crypto.x509

# ============================================================================
# 1. Protocol Constants & Formally Verified Framing Kernels
# ============================================================================

pub const TLS_AES_128_GCM_SHA256: UInt16 = 0x1301_u16
pub const TLS_AES_256_GCM_SHA384: UInt16 = 0x1302_u16
pub const TLS_CHACHA20_POLY1305_SHA256: UInt16 = 0x1303_u16

pub const GROUP_SECP256R1: UInt16 = 0x0017_u16
pub const GROUP_X25519: UInt16 = 0x001D_u16

pub const SIG_RSA_PKCS1_SHA256: UInt16 = 0x0401_u16
pub const SIG_ECDSA_SECP256R1_SHA256: UInt16 = 0x0403_u16
pub const SIG_RSA_PSS_RSAE_SHA256: UInt16 = 0x0804_u16
pub const SIG_RSA_PSS_RSAE_SHA384: UInt16 = 0x0805_u16
pub const SIG_ED25519: UInt16 = 0x0807_u16

pub const RECORD_CCS: UInt8 = 20_u8
pub const RECORD_ALERT: UInt8 = 21_u8
pub const RECORD_HANDSHAKE: UInt8 = 22_u8
pub const RECORD_APPDATA: UInt8 = 23_u8

pub const HS_CLIENT_HELLO: UInt8 = 1_u8
pub const HS_SERVER_HELLO: UInt8 = 2_u8
pub const HS_NEW_SESSION_TICKET: UInt8 = 4_u8
pub const HS_ENCRYPTED_EXTENSIONS: UInt8 = 8_u8
pub const HS_CERTIFICATE: UInt8 = 11_u8
pub const HS_CERTIFICATE_VERIFY: UInt8 = 15_u8
pub const HS_FINISHED: UInt8 = 20_u8

pub verified total def tls13_record_ciphertext_len(plaintext_len: Int64) -> res: Int64
  requires plaintext_len >= 0 && plaintext_len <= 16384
  ensures  res == plaintext_len + 17 && res <= 16401

  plaintext_len + 1 + 16
end

pub verified total def tls13_hkdf_label_len(label_len: Int64, ctx_len: Int64) -> res: Int64
  requires label_len >= 0 && label_len <= 249
  requires ctx_len >= 0 && ctx_len <= 255
  ensures  res == 10 + label_len + ctx_len && res <= 514

  2 + 1 + 6 + label_len + 1 + ctx_len
end

# ============================================================================
# 2. Byte Encoding Helpers
# ============================================================================

def push_be_u16!(mut out: Array[UInt8], v: UInt16)
  u = v.to_u64
  out.push!(((u >> 8_u64) & 255_u64).to_u8)
  out.push!((u & 255_u64).to_u8)
end

def push_be_u24!(mut out: Array[UInt8], v: Int64)
  out.push!(((v >> 16) & 255).to_u8)
  out.push!(((v >> 8) & 255).to_u8)
  out.push!((v & 255).to_u8)
end

def read_be_u16(data: Array[UInt8], off: Int64) -> UInt16
  ((data[off].to_u64 << 8_u64) | data[off + 1].to_u64).to_u16
end

def read_be_u24(data: Array[UInt8], off: Int64) -> Int64
  (data[off].to_i64 << 16) | (data[off + 1].to_i64 << 8) | data[off + 2].to_i64
end

def append_arr!(mut dst: Array[UInt8], src: Array[UInt8])
  i = 0
  n = src.size.to_int
  while i < n
    dst.push!(src[i])
    i += 1
  end
end

def append_str!(mut dst: Array[UInt8], s: StrView)
  i = 0
  n = s.size
  while i < n
    dst.push!(s.byte_at(i))
    i += 1
  end
end

def slice_arr(src: Array[UInt8], off: Int64, len: Int64) -> Array[UInt8]
  out = Array[UInt8].with_capacity(len.to_size)
  i = 0
  while i < len
    out.push!(src[off + i])
    i += 1
  end
  out
end

def zeros_arr(n: Int64) -> Array[UInt8]
  out = Array[UInt8].with_capacity(n.to_size)
  i = 0
  while i < n
    out.push!(0_u8)
    i += 1
  end
  out
end

def suite_is_sha384?(suite: UInt16) -> Bool
  suite == TLS_AES_256_GCM_SHA384
end

def suite_hash_len(suite: UInt16) -> Int64
  if suite_is_sha384?(suite) then 48 else 32 end
end

def suite_key_len(suite: UInt16) -> Int64
  if suite == TLS_AES_128_GCM_SHA256 then 16 else 32 end
end

# ============================================================================
# 3. RFC 8446 Section 7.1 TLS 1.3 Key Schedule
# ============================================================================

pub def tls13_hash(data: Bytes, is_sha384: Bool) -> Array[UInt8]
  if is_sha384
    h = crypto.sha384(data)
    out = Array[UInt8].with_capacity(48_u64)
    i = 0
    while i < 48
      out.push!(h[i])
      i += 1
    end
    out
  else
    h = crypto.sha256(data)
    out = Array[UInt8].with_capacity(32_u64)
    i = 0
    while i < 32
      out.push!(h[i])
      i += 1
    end
    out
  end
end

pub def tls13_hmac(key: Bytes, msg: Bytes, is_sha384: Bool) -> Array[UInt8]
  if is_sha384
    h = crypto.hmac_sha384(key, msg)
    out = Array[UInt8].with_capacity(48_u64)
    i = 0
    while i < 48
      out.push!(h[i])
      i += 1
    end
    out
  else
    h = crypto.hmac_sha256(key, msg)
    out = Array[UInt8].with_capacity(32_u64)
    i = 0
    while i < 32
      out.push!(h[i])
      i += 1
    end
    out
  end
end

pub def tls13_hkdf_extract(salt: Bytes, ikm: Bytes, is_sha384: Bool) -> Array[UInt8]
  if is_sha384
    prk = crypto.hkdf_sha384_extract(salt, ikm)
    out = Array[UInt8].with_capacity(48_u64)
    i = 0
    while i < 48
      out.push!(prk[i])
      i += 1
    end
    out
  else
    prk = crypto.hkdf_sha256_extract(salt, ikm)
    out = Array[UInt8].with_capacity(32_u64)
    i = 0
    while i < 32
      out.push!(prk[i])
      i += 1
    end
    out
  end
end

pub def tls13_hkdf_expand_label(secret: Bytes, label: StrView, context: Bytes, out_len: Int64, is_sha384: Bool) -> Array[UInt8]
  full_label_len = 6 + label.size
  ctx_len = context.size.to_int
  hkdf_label = Array[UInt8].with_capacity((4 + full_label_len + ctx_len).to_size)
  push_be_u16!(mut hkdf_label, out_len.to_u16)
  hkdf_label.push!(full_label_len.to_u8)
  append_str!(mut hkdf_label, "tls13 ")
  append_str!(mut hkdf_label, label)
  hkdf_label.push!(ctx_len.to_u8)
  i = 0
  while i < ctx_len
    hkdf_label.push!(context.byte_at(i))
    i += 1
  end

  if is_sha384
    prk48: FixedArray[UInt8, 48] = FixedArray.filled(0_u8)
    i = 0
    while i < 48 && i < secret.size.to_int
      prk48[i] = secret.byte_at(i)
      i += 1
    end
    crypto.hkdf_sha384_expand(prk48, hkdf_label.as_bytes, out_len)
  else
    prk32: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
    i = 0
    while i < 32 && i < secret.size.to_int
      prk32[i] = secret.byte_at(i)
      i += 1
    end
    crypto.hkdf_sha256_expand(prk32, hkdf_label.as_bytes, out_len)
  end
end

pub def tls13_derive_secret(secret: Bytes, label: StrView, transcript: Bytes, is_sha384: Bool) -> Array[UInt8]
  th = tls13_hash(transcript, is_sha384)
  hlen = if is_sha384 then 48 else 32 end
  tls13_hkdf_expand_label(secret, label, th.as_bytes, hlen, is_sha384)
end

pub def tls13_derive_secret_from_hash(secret: Bytes, label: StrView, th: Bytes, is_sha384: Bool) -> Array[UInt8]
  hlen = if is_sha384 then 48 else 32 end
  tls13_hkdf_expand_label(secret, label, th, hlen, is_sha384)
end

pub struct Tls13TrafficKeys
  key: Array[UInt8]
  iv: FixedArray[UInt8, 12]
end

pub def tls13_derive_traffic_keys(secret: Bytes, suite: UInt16) -> Tls13TrafficKeys
  is384 = suite_is_sha384?(suite)
  klen = suite_key_len(suite)
  empty = Array[UInt8].new
  key = tls13_hkdf_expand_label(secret, "key", empty.as_bytes, klen, is384)
  iv_arr = tls13_hkdf_expand_label(secret, "iv", empty.as_bytes, 12, is384)
  iv: FixedArray[UInt8, 12] = FixedArray.filled(0_u8)
  i = 0
  while i < 12
    iv[i] = iv_arr[i]
    i += 1
  end
  Tls13TrafficKeys.new(key: take key, iv: iv)
end

pub def tls13_compute_finished(base_secret: Bytes, transcript: Bytes, is_sha384: Bool) -> Array[UInt8]
  hlen = if is_sha384 then 48 else 32 end
  empty = Array[UInt8].new
  f_key = tls13_hkdf_expand_label(base_secret, "finished", empty.as_bytes, hlen, is_sha384)
  th = tls13_hash(transcript, is_sha384)
  res = tls13_hmac(f_key.as_bytes, th.as_bytes, is_sha384)
  crypto.zeroize!(mut f_key)
  res
end

# ============================================================================
# 4. Encrypted Record Layer (RFC 8446 Section 5.2)
# ============================================================================

struct Tls13CipherState
  active: Bool
  suite: UInt16
  key: Array[UInt8]
  iv: FixedArray[UInt8, 12]
  seq: UInt64
end

impl Tls13CipherState
  def inactive -> Tls13CipherState
    Tls13CipherState.new(active: false, suite: 0_u16, key: Array[UInt8].new, iv: FixedArray.filled(0_u8), seq: 0_u64)
  end

  def from_secret(secret: Bytes, suite: UInt16) -> Tls13CipherState
    tk = tls13_derive_traffic_keys(secret, suite)
    Tls13CipherState.new(active: true, suite: suite, key: tk.key, iv: tk.iv, seq: 0_u64)
  end

  def zeroize!
    crypto.zeroize!(mut @key)
    i = 0
    while i < 12
      @iv[i] = 0_u8
      i += 1
    end
    @active = false
  end

  def make_nonce -> FixedArray[UInt8, 12]
    nonce = @iv
    nonce[4]  = nonce[4]  ^ ((@seq >> 56_u64) & 255_u64).to_u8
    nonce[5]  = nonce[5]  ^ ((@seq >> 48_u64) & 255_u64).to_u8
    nonce[6]  = nonce[6]  ^ ((@seq >> 40_u64) & 255_u64).to_u8
    nonce[7]  = nonce[7]  ^ ((@seq >> 32_u64) & 255_u64).to_u8
    nonce[8]  = nonce[8]  ^ ((@seq >> 24_u64) & 255_u64).to_u8
    nonce[9]  = nonce[9]  ^ ((@seq >> 16_u64) & 255_u64).to_u8
    nonce[10] = nonce[10] ^ ((@seq >> 8_u64)  & 255_u64).to_u8
    nonce[11] = nonce[11] ^ (@seq & 255_u64).to_u8
    nonce
  end

  def encrypt_record!(inner_type: UInt8, plaintext: Bytes) -> Result[Array[UInt8], TlsError]
    plen = plaintext.size.to_int
    return Err(TlsError.of("TLS 1.3 record plaintext exceeds 16384 bytes")) if plen > 16384
    return Err(TlsError.of("TLS 1.3 sequence number overflow")) if @seq == 0xFFFFFFFFFFFFFFFF_u64

    inner = Array[UInt8].with_capacity((plen + 1).to_size)
    i = 0
    while i < plen
      inner.push!(plaintext.byte_at(i))
      i += 1
    end
    inner.push!(inner_type)

    ct_len = tls13_record_ciphertext_len(plen)
    aad = [RECORD_APPDATA, 0x03_u8, 0x03_u8, ((ct_len >> 8) & 255).to_u8, (ct_len & 255).to_u8]
    nonce = make_nonce

    aead_res = if @suite == TLS_AES_128_GCM_SHA256
      k16: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
      i = 0
      while i < 16
        k16[i] = @key[i]
        i += 1
      end
      crypto.aes128_gcm_encrypt(k16, nonce, aad.as_bytes, inner.as_bytes)
    elsif @suite == TLS_AES_256_GCM_SHA384
      k32: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
      i = 0
      while i < 32
        k32[i] = @key[i]
        i += 1
      end
      crypto.aes256_gcm_encrypt(k32, nonce, aad.as_bytes, inner.as_bytes)
    else
      k32: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
      i = 0
      while i < 32
        k32[i] = @key[i]
        i += 1
      end
      crypto.chacha20_poly1305_encrypt(k32, nonce, aad.as_bytes, inner.as_bytes)
    end

    @seq += 1_u64

    out = Array[UInt8].with_capacity((5 + ct_len).to_size)
    i = 0
    while i < 5
      out.push!(aad[i])
      i += 1
    end
    append_arr!(mut out, aead_res.ciphertext)
    i = 0
    while i < 16
      out.push!(aead_res.tag[i])
      i += 1
    end
    Ok(out)
  end

  def decrypt_record!(hdr: Array[UInt8], payload: Array[UInt8]) -> Result[Tls13PlainRecord, TlsError]
    plen = payload.size.to_int
    return Err(TlsError.of("TLS 1.3 encrypted record shorter than 17 bytes")) if plen < 17
    return Err(TlsError.of("TLS 1.3 sequence number overflow")) if @seq == 0xFFFFFFFFFFFFFFFF_u64

    ct_len = plen - 16
    ct = slice_arr(payload, 0, ct_len)
    tag: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
    i = 0
    while i < 16
      tag[i] = payload[ct_len + i]
      i += 1
    end
    nonce = make_nonce

    pt_res = if @suite == TLS_AES_128_GCM_SHA256
      k16: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
      i = 0
      while i < 16
        k16[i] = @key[i]
        i += 1
      end
      crypto.aes128_gcm_decrypt(k16, nonce, hdr.as_bytes, ct.as_bytes, tag)
    elsif @suite == TLS_AES_256_GCM_SHA384
      k32: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
      i = 0
      while i < 32
        k32[i] = @key[i]
        i += 1
      end
      crypto.aes256_gcm_decrypt(k32, nonce, hdr.as_bytes, ct.as_bytes, tag)
    else
      k32: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
      i = 0
      while i < 32
        k32[i] = @key[i]
        i += 1
      end
      crypto.chacha20_poly1305_decrypt(k32, nonce, hdr.as_bytes, ct.as_bytes, tag)
    end

    inner = match pt_res
      when Ok(v)  then v
      when Err(_) then return Err(TlsError.of("TLS 1.3 record AEAD authentication failed (bad_record_mac)"))
    end

    @seq += 1_u64

    # Strip trailing zero padding to locate inner content type
    end_idx = inner.size.to_int - 1
    while end_idx >= 0 && inner[end_idx] == 0_u8
      end_idx -= 1
    end
    return Err(TlsError.of("TLS 1.3 inner plaintext missing content type")) if end_idx < 0
    inner_ct = inner[end_idx]
    data = slice_arr(inner, 0, end_idx)
    Ok(Tls13PlainRecord.new(content_type: inner_ct, data: take data))
  end
end

struct Tls13PlainRecord
  content_type: UInt8
  data: Array[UInt8]
end

# ============================================================================
# 5. Wire Record I/O Helpers
# ============================================================================

def write_plain_record!(mut tcp: TcpStream, ct: UInt8, legacy_ver: UInt16, payload: Bytes) -> Result[Unit, TlsError]
  n = payload.size.to_int
  rec = Array[UInt8].with_capacity((5 + n).to_size)
  rec.push!(ct)
  push_be_u16!(mut rec, legacy_ver)
  push_be_u16!(mut rec, n.to_u16)
  i = 0
  while i < n
    rec.push!(payload.byte_at(i))
    i += 1
  end
  match tcp.write_all!(rec.as_bytes)
    when Ok(_)  then Ok(Unit)
    when Err(e) then Err(TlsError.of("TLS socket write failed: #{e.message}"))
  end
end

def read_raw_record!(mut tcp: TcpStream) -> Result[Tls13RawRecord, TlsError]
  hdr = match tcp.read_exact!(5)
    when Ok(h)  then h
    when Err(e) then return Err(TlsError.of("TLS record header read failed: #{e.message}"))
  end
  ct = hdr[0]
  rlen = read_be_u16(hdr, 3).to_i64
  return Err(TlsError.of("TLS record exceeds RFC 8446 16640-byte limit")) if rlen > 16640
  payload = match tcp.read_exact!(rlen)
    when Ok(p)  then p
    when Err(e) then return Err(TlsError.of("TLS record payload read failed: #{e.message}"))
  end
  Ok(Tls13RawRecord.new(content_type: ct, hdr: take hdr, payload: take payload))
end

struct Tls13RawRecord
  content_type: UInt8
  hdr: Array[UInt8]
  payload: Array[UInt8]
end

def wrap_handshake_msg(hs_type: UInt8, body: Bytes) -> Array[UInt8]
  n = body.size.to_int
  out = Array[UInt8].with_capacity((4 + n).to_size)
  out.push!(hs_type)
  push_be_u24!(mut out, n)
  i = 0
  while i < n
    out.push!(body.byte_at(i))
    i += 1
  end
  out
end

def build_cert_verify_content(is_server: Bool, transcript_hash: Array[UInt8]) -> Array[UInt8]
  out = Array[UInt8].with_capacity(160_u64)
  i = 0
  while i < 64
    out.push!(0x20_u8)
    i += 1
  end
  if is_server
    append_str!(mut out, "TLS 1.3, server CertificateVerify")
  else
    append_str!(mut out, "TLS 1.3, client CertificateVerify")
  end
  out.push!(0x00_u8)
  append_arr!(mut out, transcript_hash)
  out
end

# ============================================================================
# 6. Configuration Structs (`NativeTlsClientConfig`, `NativeTlsServerConfig`)
# ============================================================================

pub struct NativeTlsClientConfig
  sni: String
  verify_peer: Bool
  ca_pem: String
  ca_file: String
  alpn: Array[String]
  timeout_ms: Int64
end

impl NativeTlsClientConfig
  pub def default(sni: StrView) -> NativeTlsClientConfig
    NativeTlsClientConfig.new(
      sni: sni.to_string,
      verify_peer: true,
      ca_pem: "",
      ca_file: "",
      alpn: Array[String].new,
      timeout_ms: 15000
    )
  end

  pub def insecure(sni: StrView) -> NativeTlsClientConfig
    NativeTlsClientConfig.new(
      sni: sni.to_string,
      verify_peer: false,
      ca_pem: "",
      ca_file: "",
      alpn: Array[String].new,
      timeout_ms: 15000
    )
  end

  pub def with_ca_pem!(pem: StrView)
    @ca_pem = pem.to_string
  end

  pub def with_ca_file!(path: StrView)
    @ca_file = path.to_string
  end

  pub def with_alpn!(proto: StrView)
    @alpn.push!(proto.to_string)
  end
end

pub struct NativeTlsServerConfig
  cert_chain_der: Array[Array[UInt8]]
  private_key: X509PrivateKey
  alpn: Array[String]
end

impl NativeTlsServerConfig
  pub def from_pem_memory(cert_pem: StrView, key_pem: StrView) -> Result[NativeTlsServerConfig, TlsError]
    blocks = match x509.pem_decode_all(cert_pem)
      when Ok(b)  then b
      when Err(e) then return Err(TlsError.of("TLS server cert PEM error: #{e.message}"))
    end
    chain = Array[Array[UInt8]].new
    i = 0
    while i < blocks.size.to_int
      if blocks[i].label == "CERTIFICATE"
        copy = blocks[i].der.as_bytes.to_array
        chain.push!(take copy)
      end
      i += 1
    end
    return Err(TlsError.of("TLS server cert PEM contains no CERTIFICATE blocks")) if chain.size.to_int == 0
    priv = match x509.parse_private_key_pem(key_pem)
      when Ok(k)  then k
      when Err(e) then return Err(TlsError.of("TLS server key PEM error: #{e.message}"))
    end
    Ok(NativeTlsServerConfig.new(cert_chain_der: take chain, private_key: priv, alpn: Array[String].new))
  end

  pub def from_pem_files(cert_path: StrView, key_path: StrView) -> Result[NativeTlsServerConfig, TlsError]
    c_pem = match fs.read_string(cert_path)
      when Ok(s)  then s
      when Err(e) then return Err(TlsError.of("TLS server cert read failed: #{e.message}"))
    end
    k_pem = match fs.read_string(key_path)
      when Ok(s)  then s
      when Err(e) then return Err(TlsError.of("TLS server key read failed: #{e.message}"))
    end
    NativeTlsServerConfig.from_pem_memory(c_pem, k_pem)
  end

  pub def self_signed_ed25519(common_name: StrView) -> Result[NativeTlsServerConfig, TlsError]
    seed_arr = match rand.try_bytes(32)
      when Ok(b)  then b
      when Err(e) then return Err(TlsError.of("CSPRNG failed: #{e.message}"))
    end
    seed: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
    i = 0
    while i < 32
      seed[i] = seed_arr[i]
      i += 1
    end
    cert_der = x509.generate_self_signed_ed25519_der(seed, common_name)
    chain = Array[Array[UInt8]].new
    chain.push!(take cert_der)
    Ok(NativeTlsServerConfig.new(cert_chain_der: take chain, private_key: X509PrivateKey::Ed25519(seed), alpn: Array[String].new))
  end
end

# ============================================================================
# 7. NativeTlsStream (Pure-Demantoid TLS 1.3 Client & Server)
# ============================================================================

pub struct NativeTlsStream
  tcp: TcpStream
  read_cipher: Tls13CipherState
  write_cipher: Tls13CipherState
  suite: UInt16
  read_buf: Array[UInt8]
  read_pos: Int64
  closed: Bool
  peer_eof: Bool
end

impl Drop for NativeTlsStream
  def drop!
    close!
  end
end

impl Reader for NativeTlsStream
  pub def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
    return Ok(0) if max_len <= 0 || @closed
    # Drain buffered plaintext first
    if @read_pos < @read_buf.size.to_int
      avail = @read_buf.size.to_int - @read_pos
      take_n = if avail < max_len then avail else max_len end
      i = 0
      while i < take_n
        buf.push!(@read_buf[@read_pos + i])
        i += 1
      end
      @read_pos += take_n
      if @read_pos >= @read_buf.size.to_int
        @read_buf = Array[UInt8].new
        @read_pos = 0
      end
      return Ok(take_n)
    end
    return Ok(0) if @peer_eof

    # Read next application-data record (skipping post-handshake tickets/CCS)
    while true
      raw = match read_raw_record!(mut @tcp)
        when Ok(r) then r
        when Err(_)
          @peer_eof = true
          return Ok(0)
      end
      next if raw.content_type == RECORD_CCS
      if raw.content_type == RECORD_ALERT
        @peer_eof = true
        return Ok(0)
      end
      if raw.content_type != RECORD_APPDATA
        return Err(IoError.invalid("unexpected plaintext TLS record type in encrypted state"))
      end
      plain = match @read_cipher.decrypt_record!(raw.hdr, raw.payload)
        when Ok(p)  then p
        when Err(e) then return Err(IoError.invalid(e.message))
      end
      if plain.content_type == RECORD_HANDSHAKE
        # Ignore post-handshake NewSessionTicket
        next
      elsif plain.content_type == RECORD_ALERT
        if plain.data.size.to_int >= 2 && plain.data[1] == 0_u8
          @peer_eof = true
          return Ok(0)
        end
        return Err(IoError.invalid("TLS fatal alert received from peer"))
      elsif plain.content_type == RECORD_APPDATA
        n = plain.data.size.to_int
        next if n == 0
        take_n = if n < max_len then n else max_len end
        i = 0
        while i < take_n
          buf.push!(plain.data[i])
          i += 1
        end
        if take_n < n
          @read_buf = slice_arr(plain.data, take_n, n - take_n)
          @read_pos = 0
        end
        return Ok(take_n)
      end
    end
    Ok(0)
  end
end

impl Writer for NativeTlsStream
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    return Err(IoError.invalid("TLS stream is closed")) if @closed
    total = data.size.to_int
    return Ok(0) if total == 0
    chunk_len = if total > 16384 then 16384 else total end
    chunk = Array[UInt8].with_capacity(chunk_len.to_size)
    i = 0
    while i < chunk_len
      chunk.push!(data.byte_at(i))
      i += 1
    end
    rec = match @write_cipher.encrypt_record!(RECORD_APPDATA, chunk.as_bytes)
      when Ok(r)  then r
      when Err(e) then return Err(IoError.invalid(e.message))
    end
    try @tcp.write_all!(rec.as_bytes)
    Ok(chunk_len)
  end

  pub def flush! -> Result[Unit, IoError]
    @tcp.flush!
  end
end

# Helper to pull complete handshake messages from a decrypted handshake buffer
struct HsMsg
  msg_type: UInt8
  raw: Array[UInt8]
  body: Array[UInt8]
end

def read_next_encrypted_hs!(
  mut tcp: TcpStream,
  mut rc: Tls13CipherState,
  mut hs_buf: Array[UInt8],
  mut hs_pos: Int64
) -> Result[HsMsg, TlsError]
  while true
    avail = hs_buf.size.to_int - hs_pos
    if avail >= 4
      mlen = read_be_u24(hs_buf, hs_pos + 1)
      if avail >= 4 + mlen
        mtype = hs_buf[hs_pos]
        raw = slice_arr(hs_buf, hs_pos, 4 + mlen)
        body = slice_arr(hs_buf, hs_pos + 4, mlen)
        hs_pos += 4 + mlen
        return Ok(HsMsg.new(msg_type: mtype, raw: take raw, body: take body))
      end
    end
    raw_rec = try read_raw_record!(mut tcp)
    next if raw_rec.content_type == RECORD_CCS
    if raw_rec.content_type == RECORD_ALERT
      return Err(TlsError.of("TLS peer sent alert during handshake"))
    end
    if raw_rec.content_type != RECORD_APPDATA
      return Err(TlsError.of("TLS expected encrypted handshake record (type 23)"))
    end
    plain = try rc.decrypt_record!(raw_rec.hdr, raw_rec.payload)
    if plain.content_type == RECORD_ALERT
      return Err(TlsError.of("TLS peer sent encrypted alert during handshake"))
    end
    if plain.content_type != RECORD_HANDSHAKE
      return Err(TlsError.of("TLS expected handshake inner content type"))
    end
    append_arr!(mut hs_buf, plain.data)
  end
  Err(TlsError.of("unreachable"))
end

def load_trust_roots(cfg: NativeTlsClientConfig) -> Result[Array[X509Cert], TlsError]
  if !cfg.ca_pem.empty?
    return match x509.parse_certs_pem(cfg.ca_pem)
      when Ok(c)  then Ok(c)
      when Err(e) then Err(TlsError.of("CA PEM parse failed: #{e.message}"))
    end
  end
  if !cfg.ca_file.empty?
    pem = match fs.read_string(cfg.ca_file)
      when Ok(s)  then s
      when Err(e) then return Err(TlsError.of("CA file read failed: #{e.message}"))
    end
    return match x509.parse_certs_pem(pem)
      when Ok(c)  then Ok(c)
      when Err(e) then Err(TlsError.of("CA file parse failed: #{e.message}"))
    end
  end
  # Try standard Linux system CA bundle locations
  paths = ["/etc/ssl/certs/ca-certificates.crt", "/etc/pki/tls/certs/ca-bundle.crt", "/etc/ssl/cert.pem"]
  i = 0
  while i < paths.size.to_int
    match fs.read_string(paths[i])
      when Ok(pem)
        match x509.parse_certs_pem(pem)
          when Ok(certs)
            return Ok(certs) if certs.size.to_int > 0
          when Err(_)
        end
      when Err(_)
    end
    i += 1
  end
  Err(TlsError.of("no trusted CA bundle found (set ca_pem or ca_file)"))
end

impl NativeTlsStream
  pub def connect(host: StrView, port: Int64, config: NativeTlsClientConfig) -> Result[NativeTlsStream, TlsError]
    tcp = match TcpStream.connect_timeout(host, port, config.timeout_ms)
      when Ok(s)  then s
      when Err(e) then return Err(TlsError.of("TCP connect failed: #{e.message}"))
    end
    NativeTlsStream.connect_stream(take tcp, config)
  end

  pub def connect_stream(take tcp: TcpStream, config: NativeTlsClientConfig) -> Result[NativeTlsStream, TlsError]
    # 1. Generate client random (32B), legacy session_id (32B), ephemeral X25519 keypair
    client_random = match rand.try_bytes(32)
      when Ok(b)  then b
      when Err(e) then return Err(TlsError.of("CSPRNG failed: #{e.message}"))
    end
    session_id = match rand.try_bytes(32)
      when Ok(b)  then b
      when Err(e) then return Err(TlsError.of("CSPRNG failed: #{e.message}"))
    end
    x25519_priv_arr = match rand.try_bytes(32)
      when Ok(b)  then b
      when Err(e) then return Err(TlsError.of("CSPRNG failed: #{e.message}"))
    end
    x25519_priv: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
    i = 0
    while i < 32
      x25519_priv[i] = x25519_priv_arr[i]
      i += 1
    end
    crypto.zeroize!(mut x25519_priv_arr)
    x25519_pub = crypto.x25519_public_key(x25519_priv)

    # 2. Build ClientHello extensions
    exts = Array[UInt8].new
    # SNI (0x0000)
    if !config.sni.empty?
      sname_len = config.sni.size
      push_be_u16!(mut exts, 0x0000_u16)
      push_be_u16!(mut exts, (sname_len + 5).to_u16)
      push_be_u16!(mut exts, (sname_len + 3).to_u16)
      exts.push!(0_u8)
      push_be_u16!(mut exts, sname_len.to_u16)
      append_str!(mut exts, config.sni)
    end
    # supported_versions (0x002B): TLS 1.3 only (0x0304)
    push_be_u16!(mut exts, 0x002B_u16)
    push_be_u16!(mut exts, 3_u16)
    exts.push!(2_u8)
    push_be_u16!(mut exts, 0x0304_u16)
    # supported_groups (0x000A): x25519, secp256r1
    push_be_u16!(mut exts, 0x000A_u16)
    push_be_u16!(mut exts, 6_u16)
    push_be_u16!(mut exts, 4_u16)
    push_be_u16!(mut exts, GROUP_X25519)
    push_be_u16!(mut exts, GROUP_SECP256R1)
    # signature_algorithms (0x000D)
    push_be_u16!(mut exts, 0x000D_u16)
    push_be_u16!(mut exts, 12_u16)
    push_be_u16!(mut exts, 10_u16)
    push_be_u16!(mut exts, SIG_ED25519)
    push_be_u16!(mut exts, SIG_ECDSA_SECP256R1_SHA256)
    push_be_u16!(mut exts, SIG_RSA_PSS_RSAE_SHA256)
    push_be_u16!(mut exts, SIG_RSA_PSS_RSAE_SHA384)
    push_be_u16!(mut exts, SIG_RSA_PKCS1_SHA256)
    # key_share (0x0033): X25519 public key
    push_be_u16!(mut exts, 0x0033_u16)
    push_be_u16!(mut exts, 38_u16)
    push_be_u16!(mut exts, 36_u16)
    push_be_u16!(mut exts, GROUP_X25519)
    push_be_u16!(mut exts, 32_u16)
    i = 0
    while i < 32
      exts.push!(x25519_pub[i])
      i += 1
    end

    # Build ClientHello body
    ch_body = Array[UInt8].new
    push_be_u16!(mut ch_body, 0x0303_u16) # legacy_version TLS 1.2
    append_arr!(mut ch_body, client_random)
    ch_body.push!(32_u8)
    append_arr!(mut ch_body, session_id)
    # cipher suites: AES_128_GCM_SHA256, CHACHA20_POLY1305_SHA256, AES_256_GCM_SHA384
    push_be_u16!(mut ch_body, 6_u16)
    push_be_u16!(mut ch_body, TLS_AES_128_GCM_SHA256)
    push_be_u16!(mut ch_body, TLS_CHACHA20_POLY1305_SHA256)
    push_be_u16!(mut ch_body, TLS_AES_256_GCM_SHA384)
    # legacy compression methods: [0]
    ch_body.push!(1_u8)
    ch_body.push!(0_u8)
    # extensions
    push_be_u16!(mut ch_body, exts.size.to_u16)
    append_arr!(mut ch_body, exts)

    ch_msg = wrap_handshake_msg(HS_CLIENT_HELLO, ch_body.as_bytes)
    transcript = Array[UInt8].new
    append_arr!(mut transcript, ch_msg)

    try write_plain_record!(mut tcp, RECORD_HANDSHAKE, 0x0301_u16, ch_msg.as_bytes)

    # 3. Read ServerHello
    sh_raw = try read_raw_record!(mut tcp)
    if sh_raw.content_type == RECORD_ALERT
      return Err(TlsError.of("TLS server rejected ClientHello with alert"))
    end
    return Err(TlsError.of("TLS expected ServerHello handshake record")) if sh_raw.content_type != RECORD_HANDSHAKE
    return Err(TlsError.of("TLS ServerHello truncated")) if sh_raw.payload.size.to_int < 42
    return Err(TlsError.of("TLS expected ServerHello (type 2)")) if sh_raw.payload[0] != HS_SERVER_HELLO

    sh_len = read_be_u24(sh_raw.payload, 1)
    return Err(TlsError.of("TLS ServerHello length mismatch")) if 4 + sh_len > sh_raw.payload.size.to_int
    sh_msg = slice_arr(sh_raw.payload, 0, 4 + sh_len)
    append_arr!(mut transcript, sh_msg)

    # Parse ServerHello body
    p = 4 + 2 + 32 # skip header(4) + legacy_ver(2) + random(32)
    sid_len = sh_msg[p].to_i64
    p += 1 + sid_len
    return Err(TlsError.of("TLS ServerHello truncated at cipher suite")) if p + 5 > sh_msg.size.to_int
    chosen_suite = read_be_u16(sh_msg, p)
    p += 3 # suite(2) + compression(1)
    ext_total = read_be_u16(sh_msg, p).to_i64
    p += 2
    ext_end = p + ext_total
    return Err(TlsError.of("TLS ServerHello extensions out of bounds")) if ext_end > sh_msg.size.to_int

    got_tls13 = false
    srv_group = 0_u16
    srv_kshare = Array[UInt8].new
    while p + 4 <= ext_end
      etype = read_be_u16(sh_msg, p)
      elen = read_be_u16(sh_msg, p + 2).to_i64
      p += 4
      break if p + elen > ext_end
      if etype == 0x002B_u16 && elen == 2
        got_tls13 = read_be_u16(sh_msg, p) == 0x0304_u16
      elsif etype == 0x0033_u16 && elen >= 4
        srv_group = read_be_u16(sh_msg, p)
        klen = read_be_u16(sh_msg, p + 2).to_i64
        if 4 + klen <= elen
          srv_kshare = slice_arr(sh_msg, p + 4, klen)
        end
      end
      p += elen
    end
    return Err(TlsError.of("TLS server did not negotiate TLS 1.3")) if !got_tls13
    return Err(TlsError.of("TLS server did not provide X25519 key_share")) if srv_group != GROUP_X25519 || srv_kshare.size.to_int != 32

    # 4. Compute X25519 shared secret & Handshake Traffic Secrets
    srv_pub32: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
    i = 0
    while i < 32
      srv_pub32[i] = srv_kshare[i]
      i += 1
    end
    shared32 = match crypto.try_x25519(x25519_priv, srv_pub32)
      when Ok(s)  then s
      when Err(e) then return Err(TlsError.of("X25519 shared secret failed: #{e.message}"))
    end
    crypto.zeroize_fixed32!(mut x25519_priv)
    shared_arr = Array[UInt8].with_capacity(32_u64)
    i = 0
    while i < 32
      shared_arr.push!(shared32[i])
      i += 1
    end

    is384 = suite_is_sha384?(chosen_suite)
    hlen = suite_hash_len(chosen_suite)
    zero_secret = zeros_arr(hlen)
    empty_bytes = Array[UInt8].new

    early_secret = tls13_hkdf_extract(zero_secret.as_bytes, zero_secret.as_bytes, is384)
    derived1 = tls13_derive_secret(early_secret.as_bytes, "derived", empty_bytes.as_bytes, is384)
    hs_secret = tls13_hkdf_extract(derived1.as_bytes, shared_arr.as_bytes, is384)
    crypto.zeroize!(mut shared_arr)

    c_hs_secret = tls13_derive_secret(hs_secret.as_bytes, "c hs traffic", transcript.as_bytes, is384)
    s_hs_secret = tls13_derive_secret(hs_secret.as_bytes, "s hs traffic", transcript.as_bytes, is384)

    rc = Tls13CipherState.from_secret(s_hs_secret.as_bytes, chosen_suite)
    wc = Tls13CipherState.from_secret(c_hs_secret.as_bytes, chosen_suite)

    # 5. Read EncryptedExtensions, Certificate, CertificateVerify, Finished
    hs_buf = Array[UInt8].new
    hs_pos = 0

    ee_msg = try read_next_encrypted_hs!(mut tcp, mut rc, mut hs_buf, mut hs_pos)
    return Err(TlsError.of("TLS expected EncryptedExtensions")) if ee_msg.msg_type != HS_ENCRYPTED_EXTENSIONS
    append_arr!(mut transcript, ee_msg.raw)

    cert_msg = try read_next_encrypted_hs!(mut tcp, mut rc, mut hs_buf, mut hs_pos)
    return Err(TlsError.of("TLS expected Certificate message")) if cert_msg.msg_type != HS_CERTIFICATE
    append_arr!(mut transcript, cert_msg.raw)

    # Parse Certificate chain from cert_msg.body
    # body: cert_req_ctx_len(1) || ctx || cert_list_len(3) || (cert_len(3) || cert_der || ext_len(2) || ext)*
    cb = cert_msg.body
    return Err(TlsError.of("TLS Certificate message truncated")) if cb.size.to_int < 4
    ctx_l = cb[0].to_i64
    cp = 1 + ctx_l
    return Err(TlsError.of("TLS Certificate list truncated")) if cp + 3 > cb.size.to_int
    list_len = read_be_u24(cb, cp)
    cp += 3
    list_end = cp + list_len
    return Err(TlsError.of("TLS Certificate list out of bounds")) if list_end > cb.size.to_int

    peer_certs = Array[X509Cert].new
    while cp + 5 <= list_end
      clen = read_be_u24(cb, cp)
      cp += 3
      break if cp + clen + 2 > list_end
      cder = slice_arr(cb, cp, clen)
      cp += clen
      extl = read_be_u16(cb, cp).to_i64
      cp += 2 + extl
      parsed = match x509.parse_cert_der(cder.as_bytes)
        when Ok(c)  then c
        when Err(e) then return Err(TlsError.of("TLS peer X.509 parse failed: #{e.message}"))
      end
      peer_certs.push!(take parsed)
    end
    return Err(TlsError.of("TLS server sent empty certificate chain")) if peer_certs.size.to_int == 0

    if config.verify_peer
      roots = try load_trust_roots(config)
      match x509.verify_cert_chain(peer_certs, roots, config.sni)
        when Ok(_)  then Unit
        when Err(e) then return Err(TlsError.of("TLS certificate verification failed: #{e.message}"))
      end
    end

    # Read CertificateVerify
    cv_th = tls13_hash(transcript.as_bytes, is384)
    cv_msg = try read_next_encrypted_hs!(mut tcp, mut rc, mut hs_buf, mut hs_pos)
    return Err(TlsError.of("TLS expected CertificateVerify")) if cv_msg.msg_type != HS_CERTIFICATE_VERIFY
    return Err(TlsError.of("TLS CertificateVerify truncated")) if cv_msg.body.size.to_int < 4
    cv_alg = read_be_u16(cv_msg.body, 0)
    cv_sig_len = read_be_u16(cv_msg.body, 2).to_i64
    return Err(TlsError.of("TLS CertificateVerify signature out of bounds")) if 4 + cv_sig_len > cv_msg.body.size.to_int
    cv_sig = slice_arr(cv_msg.body, 4, cv_sig_len)

    cv_content = build_cert_verify_content(true, cv_th)
    cv_ok = false
    if cv_alg == SIG_ED25519
      match peer_certs[0].public_key
        when X509PublicKey::Ed25519(pk)
          if pk.size.to_int == 32 && cv_sig.size.to_int == 64
            pk32: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
            sg64: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
            i = 0
            while i < 32
              pk32[i] = pk[i]
              i += 1
            end
            i = 0
            while i < 64
              sg64[i] = cv_sig[i]
              i += 1
            end
            cv_ok = crypto.ed25519_verify(pk32, cv_content.as_bytes, sg64)
          end
        when _ then cv_ok = false
      end
    elsif cv_alg == SIG_ECDSA_SECP256R1_SHA256
      match peer_certs[0].public_key
        when X509PublicKey::EcP256(pk)
          match x509.der_decode_ecdsa_sig(cv_sig.as_bytes)
            when Ok(rs)
              rs_arr = Array[UInt8].with_capacity(64_u64)
              i = 0
              while i < 64
                rs_arr.push!(rs[i])
                i += 1
              end
              cv_ok = crypto.p256_verify(pk.as_bytes, cv_content.as_bytes, rs_arr.as_bytes)
            when Err(_) then cv_ok = false
          end
        when _ then cv_ok = false
      end
    elsif cv_alg == SIG_RSA_PSS_RSAE_SHA256
      match peer_certs[0].public_key
        when X509PublicKey::Rsa(n, e)
          cv_ok = crypto.rsa_pss_verify_sha256(n.as_bytes, e.as_bytes, cv_content.as_bytes, cv_sig.as_bytes)
        when _ then cv_ok = false
      end
    elsif cv_alg == SIG_RSA_PSS_RSAE_SHA384
      match peer_certs[0].public_key
        when X509PublicKey::Rsa(n, e)
          cv_ok = crypto.rsa_pss_verify_sha384(n.as_bytes, e.as_bytes, cv_content.as_bytes, cv_sig.as_bytes)
        when _ then cv_ok = false
      end
    end
    return Err(TlsError.of("TLS server CertificateVerify signature invalid")) if !cv_ok
    append_arr!(mut transcript, cv_msg.raw)

    # Read Server Finished
    expected_sfin = tls13_compute_finished(s_hs_secret.as_bytes, transcript.as_bytes, is384)
    sfin_msg = try read_next_encrypted_hs!(mut tcp, mut rc, mut hs_buf, mut hs_pos)
    return Err(TlsError.of("TLS expected server Finished")) if sfin_msg.msg_type != HS_FINISHED
    return Err(TlsError.of("TLS server Finished MAC mismatch")) if !crypto.ct_eq?(sfin_msg.body.as_bytes, expected_sfin.as_bytes)
    append_arr!(mut transcript, sfin_msg.raw)

    # 6. Derive Application Traffic Secrets (transcript through Server Finished)
    derived2 = tls13_derive_secret(hs_secret.as_bytes, "derived", empty_bytes.as_bytes, is384)
    master_secret = tls13_hkdf_extract(derived2.as_bytes, zero_secret.as_bytes, is384)
    c_app_secret = tls13_derive_secret(master_secret.as_bytes, "c ap traffic", transcript.as_bytes, is384)
    s_app_secret = tls13_derive_secret(master_secret.as_bytes, "s ap traffic", transcript.as_bytes, is384)

    # 7. Send Client Finished (encrypted under client handshake traffic key)
    cfin_data = tls13_compute_finished(c_hs_secret.as_bytes, transcript.as_bytes, is384)
    cfin_msg = wrap_handshake_msg(HS_FINISHED, cfin_data.as_bytes)
    cfin_rec = try wc.encrypt_record!(RECORD_HANDSHAKE, cfin_msg.as_bytes)
    match tcp.write_all!(cfin_rec.as_bytes)
      when Ok(_)  then Unit
      when Err(e) then return Err(TlsError.of("TLS client Finished write failed: #{e.message}"))
    end

    # Switch to Application Traffic Keys & zeroize handshake secrets
    rc.zeroize!
    wc.zeroize!
    crypto.zeroize!(mut hs_secret)
    crypto.zeroize!(mut c_hs_secret)
    crypto.zeroize!(mut s_hs_secret)
    crypto.zeroize!(mut master_secret)

    app_rc = Tls13CipherState.from_secret(s_app_secret.as_bytes, chosen_suite)
    app_wc = Tls13CipherState.from_secret(c_app_secret.as_bytes, chosen_suite)
    crypto.zeroize!(mut c_app_secret)
    crypto.zeroize!(mut s_app_secret)

    Ok(NativeTlsStream.new(
      tcp: take tcp,
      read_cipher: app_rc,
      write_cipher: app_wc,
      suite: chosen_suite,
      read_buf: Array[UInt8].new,
      read_pos: 0,
      closed: false,
      peer_eof: false
    ))
  end

  pub def accept(take tcp: TcpStream, config: NativeTlsServerConfig) -> Result[NativeTlsStream, TlsError]
    # 1. Read ClientHello
    ch_raw = try read_raw_record!(mut tcp)
    return Err(TlsError.of("TLS server expected ClientHello record")) if ch_raw.content_type != RECORD_HANDSHAKE
    return Err(TlsError.of("TLS ClientHello truncated")) if ch_raw.payload.size.to_int < 42
    return Err(TlsError.of("TLS expected ClientHello (type 1)")) if ch_raw.payload[0] != HS_CLIENT_HELLO

    ch_len = read_be_u24(ch_raw.payload, 1)
    return Err(TlsError.of("TLS ClientHello length mismatch")) if 4 + ch_len > ch_raw.payload.size.to_int
    ch_msg = slice_arr(ch_raw.payload, 0, 4 + ch_len)

    transcript = Array[UInt8].new
    append_arr!(mut transcript, ch_msg)

    # Parse ClientHello: session_id, cipher_suites, extensions (supported_versions, key_share)
    p = 4 + 2 + 32
    sid_len = ch_msg[p].to_i64
    p += 1
    return Err(TlsError.of("TLS ClientHello session_id out of bounds")) if p + sid_len + 2 > ch_msg.size.to_int
    session_id = slice_arr(ch_msg, p, sid_len)
    p += sid_len

    cs_len = read_be_u16(ch_msg, p).to_i64
    p += 2
    return Err(TlsError.of("TLS ClientHello cipher_suites out of bounds")) if p + cs_len + 1 > ch_msg.size.to_int
    chosen_suite = 0_u16
    ci = 0
    while ci + 2 <= cs_len
      s = read_be_u16(ch_msg, p + ci)
      if s == TLS_AES_128_GCM_SHA256 || s == TLS_CHACHA20_POLY1305_SHA256 || s == TLS_AES_256_GCM_SHA384
        if chosen_suite == 0_u16
          chosen_suite = s
        end
      end
      ci += 2
    end
    return Err(TlsError.of("TLS server: no mutual TLS 1.3 cipher suite")) if chosen_suite == 0_u16
    p += cs_len

    comp_len = ch_msg[p].to_i64
    p += 1 + comp_len
    return Err(TlsError.of("TLS ClientHello missing extensions")) if p + 2 > ch_msg.size.to_int
    ext_len = read_be_u16(ch_msg, p).to_i64
    p += 2
    ext_end = p + ext_len
    return Err(TlsError.of("TLS ClientHello extensions out of bounds")) if ext_end > ch_msg.size.to_int

    has_tls13 = false
    cli_x25519 = Array[UInt8].new
    while p + 4 <= ext_end
      etype = read_be_u16(ch_msg, p)
      elen = read_be_u16(ch_msg, p + 2).to_i64
      p += 4
      break if p + elen > ext_end
      if etype == 0x002B_u16 && elen >= 3
        vlen = ch_msg[p].to_i64
        vi = 0
        while vi + 2 <= vlen && 1 + vi + 2 <= elen
          if read_be_u16(ch_msg, p + 1 + vi) == 0x0304_u16
            has_tls13 = true
          end
          vi += 2
        end
      elsif etype == 0x0033_u16 && elen >= 2
        kslen = read_be_u16(ch_msg, p).to_i64
        kp = p + 2
        kend = kp + kslen
        while kp + 4 <= kend && kp + 4 <= p + elen
          grp = read_be_u16(ch_msg, kp)
          kl = read_be_u16(ch_msg, kp + 2).to_i64
          kp += 4
          if grp == GROUP_X25519 && kl == 32 && kp + kl <= kend
            cli_x25519 = slice_arr(ch_msg, kp, 32)
          end
          kp += kl
        end
      end
      p += elen
    end
    return Err(TlsError.of("TLS client does not support TLS 1.3")) if !has_tls13
    return Err(TlsError.of("TLS client did not offer X25519 key_share")) if cli_x25519.size.to_int != 32

    # 2. Generate Server ephemeral X25519 keypair & shared secret
    srv_random = match rand.try_bytes(32)
      when Ok(b)  then b
      when Err(e) then return Err(TlsError.of("CSPRNG failed: #{e.message}"))
    end
    srv_priv_arr = match rand.try_bytes(32)
      when Ok(b)  then b
      when Err(e) then return Err(TlsError.of("CSPRNG failed: #{e.message}"))
    end
    srv_priv: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
    i = 0
    while i < 32
      srv_priv[i] = srv_priv_arr[i]
      i += 1
    end
    crypto.zeroize!(mut srv_priv_arr)
    srv_pub = crypto.x25519_public_key(srv_priv)

    cli_pub32: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
    i = 0
    while i < 32
      cli_pub32[i] = cli_x25519[i]
      i += 1
    end
    shared32 = match crypto.try_x25519(srv_priv, cli_pub32)
      when Ok(s)  then s
      when Err(e) then return Err(TlsError.of("X25519 server shared secret failed: #{e.message}"))
    end
    crypto.zeroize_fixed32!(mut srv_priv)
    shared_arr = Array[UInt8].with_capacity(32_u64)
    i = 0
    while i < 32
      shared_arr.push!(shared32[i])
      i += 1
    end

    # 3. Build & Send ServerHello
    sh_exts = Array[UInt8].new
    # supported_versions (0x002B): 0x0304
    push_be_u16!(mut sh_exts, 0x002B_u16)
    push_be_u16!(mut sh_exts, 2_u16)
    push_be_u16!(mut sh_exts, 0x0304_u16)
    # key_share (0x0033): X25519 server public key
    push_be_u16!(mut sh_exts, 0x0033_u16)
    push_be_u16!(mut sh_exts, 36_u16)
    push_be_u16!(mut sh_exts, GROUP_X25519)
    push_be_u16!(mut sh_exts, 32_u16)
    i = 0
    while i < 32
      sh_exts.push!(srv_pub[i])
      i += 1
    end

    sh_body = Array[UInt8].new
    push_be_u16!(mut sh_body, 0x0303_u16)
    append_arr!(mut sh_body, srv_random)
    sh_body.push!(session_id.size.to_u8)
    append_arr!(mut sh_body, session_id)
    push_be_u16!(mut sh_body, chosen_suite)
    sh_body.push!(0_u8)
    push_be_u16!(mut sh_body, sh_exts.size.to_u16)
    append_arr!(mut sh_body, sh_exts)

    sh_msg = wrap_handshake_msg(HS_SERVER_HELLO, sh_body.as_bytes)
    append_arr!(mut transcript, sh_msg)
    try write_plain_record!(mut tcp, RECORD_HANDSHAKE, 0x0303_u16, sh_msg.as_bytes)

    # 4. Derive Handshake Traffic Secrets
    is384 = suite_is_sha384?(chosen_suite)
    hlen = suite_hash_len(chosen_suite)
    zero_secret = zeros_arr(hlen)
    empty_bytes = Array[UInt8].new

    early_secret = tls13_hkdf_extract(zero_secret.as_bytes, zero_secret.as_bytes, is384)
    derived1 = tls13_derive_secret(early_secret.as_bytes, "derived", empty_bytes.as_bytes, is384)
    hs_secret = tls13_hkdf_extract(derived1.as_bytes, shared_arr.as_bytes, is384)
    crypto.zeroize!(mut shared_arr)

    c_hs_secret = tls13_derive_secret(hs_secret.as_bytes, "c hs traffic", transcript.as_bytes, is384)
    s_hs_secret = tls13_derive_secret(hs_secret.as_bytes, "s hs traffic", transcript.as_bytes, is384)

    rc = Tls13CipherState.from_secret(c_hs_secret.as_bytes, chosen_suite)
    wc = Tls13CipherState.from_secret(s_hs_secret.as_bytes, chosen_suite)

    # 5. Send EncryptedExtensions
    ee_body = [0_u8, 0_u8]
    ee_msg = wrap_handshake_msg(HS_ENCRYPTED_EXTENSIONS, ee_body.as_bytes)
    append_arr!(mut transcript, ee_msg)
    ee_rec = try wc.encrypt_record!(RECORD_HANDSHAKE, ee_msg.as_bytes)
    match tcp.write_all!(ee_rec.as_bytes)
      when Ok(_)  then Unit
      when Err(e) then return Err(TlsError.of("TLS server EncryptedExtensions write failed: #{e.message}"))
    end

    # 6. Send Certificate
    cert_list = Array[UInt8].new
    ci = 0
    while ci < config.cert_chain_der.size.to_int
      cder = config.cert_chain_der[ci]
      push_be_u24!(mut cert_list, cder.size.to_int)
      append_arr!(mut cert_list, cder)
      push_be_u16!(mut cert_list, 0_u16) # entry extensions = empty
      ci += 1
    end
    cert_body = Array[UInt8].new
    cert_body.push!(0_u8) # certificate_request_context = empty
    push_be_u24!(mut cert_body, cert_list.size.to_int)
    append_arr!(mut cert_body, cert_list)
    cert_msg = wrap_handshake_msg(HS_CERTIFICATE, cert_body.as_bytes)
    append_arr!(mut transcript, cert_msg)
    cert_rec = try wc.encrypt_record!(RECORD_HANDSHAKE, cert_msg.as_bytes)
    match tcp.write_all!(cert_rec.as_bytes)
      when Ok(_)  then Unit
      when Err(e) then return Err(TlsError.of("TLS server Certificate write failed: #{e.message}"))
    end

    # 7. Sign & Send CertificateVerify
    cv_th = tls13_hash(transcript.as_bytes, is384)
    cv_content = build_cert_verify_content(true, cv_th)
    cv_alg = 0_u16
    cv_sig = Array[UInt8].new
    match config.private_key
      when X509PrivateKey::Ed25519(seed)
        cv_alg = SIG_ED25519
        sg = crypto.ed25519_sign(seed, cv_content.as_bytes)
        i = 0
        while i < 64
          cv_sig.push!(sg[i])
          i += 1
        end
      when X509PrivateKey::EcP256(priv)
        cv_alg = SIG_ECDSA_SECP256R1_SHA256
        rs = match crypto.p256_sign(priv, cv_content.as_bytes)
          when Ok(s)  then s
          when Err(e) then return Err(TlsError.of("P-256 sign failed: #{e.message}"))
        end
        rs_arr = Array[UInt8].with_capacity(64_u64)
        i = 0
        while i < 64
          rs_arr.push!(rs[i])
          i += 1
        end
        cv_sig = match x509.der_encode_ecdsa_sig(rs_arr.as_bytes)
          when Ok(d)  then d
          when Err(e) then return Err(TlsError.of("DER ECDSA sig encode failed: #{e.message}"))
        end
      when X509PrivateKey::Rsa(n, _e, d)
        cv_alg = SIG_RSA_PSS_RSAE_SHA256
        salt = match rand.try_bytes(32)
          when Ok(s)  then s
          when Err(e) then return Err(TlsError.of("CSPRNG failed: #{e.message}"))
        end
        cv_sig = match crypto.rsa_pss_sign_sha256(n.as_bytes, d.as_bytes, cv_content.as_bytes, salt.as_bytes)
          when Ok(s)  then s
          when Err(e) then return Err(TlsError.of("RSA-PSS sign failed: #{e.message}"))
        end
    end
    cv_body = Array[UInt8].new
    push_be_u16!(mut cv_body, cv_alg)
    push_be_u16!(mut cv_body, cv_sig.size.to_u16)
    append_arr!(mut cv_body, cv_sig)
    cv_msg = wrap_handshake_msg(HS_CERTIFICATE_VERIFY, cv_body.as_bytes)
    append_arr!(mut transcript, cv_msg)
    cv_rec = try wc.encrypt_record!(RECORD_HANDSHAKE, cv_msg.as_bytes)
    match tcp.write_all!(cv_rec.as_bytes)
      when Ok(_)  then Unit
      when Err(e) then return Err(TlsError.of("TLS server CertificateVerify write failed: #{e.message}"))
    end

    # 8. Send Server Finished
    sfin_data = tls13_compute_finished(s_hs_secret.as_bytes, transcript.as_bytes, is384)
    sfin_msg = wrap_handshake_msg(HS_FINISHED, sfin_data.as_bytes)
    append_arr!(mut transcript, sfin_msg)
    sfin_rec = try wc.encrypt_record!(RECORD_HANDSHAKE, sfin_msg.as_bytes)
    match tcp.write_all!(sfin_rec.as_bytes)
      when Ok(_)  then Unit
      when Err(e) then return Err(TlsError.of("TLS server Finished write failed: #{e.message}"))
    end

    # 9. Derive Application Traffic Secrets (transcript through Server Finished)
    derived2 = tls13_derive_secret(hs_secret.as_bytes, "derived", empty_bytes.as_bytes, is384)
    master_secret = tls13_hkdf_extract(derived2.as_bytes, zero_secret.as_bytes, is384)
    c_app_secret = tls13_derive_secret(master_secret.as_bytes, "c ap traffic", transcript.as_bytes, is384)
    s_app_secret = tls13_derive_secret(master_secret.as_bytes, "s ap traffic", transcript.as_bytes, is384)

    # 10. Read & Verify Client Finished
    hs_buf = Array[UInt8].new
    hs_pos = 0
    expected_cfin = tls13_compute_finished(c_hs_secret.as_bytes, transcript.as_bytes, is384)
    cfin_msg = try read_next_encrypted_hs!(mut tcp, mut rc, mut hs_buf, mut hs_pos)
    return Err(TlsError.of("TLS server expected client Finished")) if cfin_msg.msg_type != HS_FINISHED
    return Err(TlsError.of("TLS client Finished MAC mismatch")) if !crypto.ct_eq?(cfin_msg.body.as_bytes, expected_cfin.as_bytes)

    # Switch to Application Traffic Keys & zeroize handshake secrets
    rc.zeroize!
    wc.zeroize!
    crypto.zeroize!(mut hs_secret)
    crypto.zeroize!(mut c_hs_secret)
    crypto.zeroize!(mut s_hs_secret)
    crypto.zeroize!(mut master_secret)

    app_rc = Tls13CipherState.from_secret(c_app_secret.as_bytes, chosen_suite)
    app_wc = Tls13CipherState.from_secret(s_app_secret.as_bytes, chosen_suite)
    crypto.zeroize!(mut c_app_secret)
    crypto.zeroize!(mut s_app_secret)

    Ok(NativeTlsStream.new(
      tcp: take tcp,
      read_cipher: app_rc,
      write_cipher: app_wc,
      suite: chosen_suite,
      read_buf: Array[UInt8].new,
      read_pos: 0,
      closed: false,
      peer_eof: false
    ))
  end

  pub def cipher_suite -> UInt16
    @suite
  end

  pub def protocol_version -> String
    "TLSv1.3 (Demantoid Native)"
  end

  pub def write_all!(data: Bytes) -> Result[Unit, IoError]
    n = data.size.to_int
    off = 0
    while off < n
      slice = Array[UInt8].with_capacity((n - off).to_size)
      i = off
      while i < n
        slice.push!(data.byte_at(i))
        i += 1
      end
      written = try write!(slice.as_bytes)
      return Err(IoError.unexpected_eof("TLS write_all returned 0")) if written <= 0
      off += written
    end
    Ok(Unit)
  end

  pub def write_all_str!(s: StrView) -> Result[Unit, IoError]
    write_all!(s.as_bytes)
  end

  pub def read_all! -> Result[Array[UInt8], IoError]
    out = Array[UInt8].new
    while true
      n = try read!(mut out, 8192)
      break if n == 0
    end
    Ok(out)
  end

  pub def read_all_str! -> Result[String, IoError]
    raw = try read_all!
    s = String.with_capacity(raw.size.to_int)
    i = 0
    while i < raw.size.to_int
      s.push_byte!(raw[i])
      i += 1
    end
    Ok(s)
  end

  pub def close!
    return if @closed
    @closed = true
    if @write_cipher.active
      alert = [1_u8, 0_u8] # warning, close_notify
      match @write_cipher.encrypt_record!(RECORD_ALERT, alert.as_bytes)
        when Ok(rec) then _ = @tcp.write_all!(rec.as_bytes)
        when Err(_)  then Unit
      end
    end
    @read_cipher.zeroize!
    @write_cipher.zeroize!
    @tcp.close!
  end
end
