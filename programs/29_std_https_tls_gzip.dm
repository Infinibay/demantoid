# Program 29: Flagship Pre-v1.0 Stdlib Showcase — End-to-End HTTPS (OpenSSL TLS 1.3) + Auto-Gzip,
# Ed25519 + X25519 + AES-256-GCM Authenticated Crypto, and Typed SQLite Null/Blob Roundtrip
#
# Showcases:
#   1. `std.os.process.Command` generating an ephemeral self-signed X.509 certificate with `openssl`
#      and cleaning up temp key/cert files deterministically via `defer` + `fs.remove_file`
#   2. Loopback HTTPS server inside `task_scope` (`TcpListener.bind("127.0.0.1", 0)` +
#      `TlsStream.accept_stream`) serving a `compress.gzip_compress` payload over TLS 1.3
#   3. `HttpClient` connecting over `https://127.0.0.1:<port>/api` with `TlsConfig` verified
#      against `/tmp/dm_p29_cert.pem`, asserting TLS 1.3 handshake + automatic gzip decompression +
#      exact response body with `std.test` (`test.eq!`, `test.true!`, `test.ok!`)
#   4. Ed25519 sign/verify + X25519 key agreement + AES-256-GCM encrypt/decrypt +
#      SQLite `SqlValue::Null` (vs literal `"NULL"`) + `SqlValue::Blob` roundtrip!

module StdFlagshipHttpsTlsGzip

import std.test
import std.io.fs
import std.io.compress
import std.net
import std.net.tls
import std.net.http
import std.crypto
import std.crypto.rand
import std.data.sqlite
import std.os.process

def bytes_to_str(arr: Array[UInt8]) -> String
  mut sb = String.with_capacity(arr.size.to_int)
  i = 0
  while i < arr.size.to_int
    sb.push_byte!(arr[i])
    i += 1
  end
  sb
end

def random_fixed32 -> FixedArray[UInt8, 32]
  raw = rand.csprng_bytes(32)
  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    out[i] = raw[i]
    i += 1
  end
  out
end

def random_fixed12 -> FixedArray[UInt8, 12]
  raw = rand.csprng_bytes(12)
  out: FixedArray[UInt8, 12] = FixedArray.filled(0_u8)
  i = 0
  while i < 12
    out[i] = raw[i]
    i += 1
  end
  out
end

def https_server_worker(
    mut listener: TcpListener,
    cert_path: StrView,
    key_path: StrView,
    plain_body: StrView
  ) -> Result[String, String]
  tcp_res = listener.accept!
  if tcp_res.err?
    return Err("accept failed: #{tcp_res.unwrap_err.to_s}")
  end
  stream, _peer = tcp_res.unwrap
  _ = stream.set_timeouts!(5000, 5000)
  _ = stream.set_nodelay!(true)

  tls_res = TlsStream.accept_stream(take stream, cert_path, key_path)
  if tls_res.err?
    return Err("TLS accept failed: #{tls_res.unwrap_err.to_s}")
  end
  tstream = tls_res.unwrap
  proto = tstream.protocol_version

  req_res = http.read_request_from!(mut tstream)
  if req_res.err?
    tstream.close!
    return Err("read_request_from failed: #{req_res.unwrap_err.to_s}")
  end
  req = req_res.unwrap
  if req.path != "/api"
    tstream.close!
    return Err("unexpected request path: #{req.path}")
  end

  gz_body = compress.gzip_compress(plain_body.as_bytes.to_array)
  resp = HttpResponse.bytes(200, "application/json", gz_body)
  resp.set_header!("Content-Encoding", "gzip")
  resp.set_header!("X-Tls-Version", proto)
  resp.set_header!("Connection", "close")

  w_res = http.write_response_to!(mut tstream, resp)
  tstream.close!
  if w_res.err?
    return Err("write_response_to failed: #{w_res.unwrap_err.to_s}")
  end
  Ok(proto)
end

def test_https_tls13_and_auto_gzip
  puts "  [1/3] Generating ephemeral X.509 cert + running loopback HTTPS (TLS 1.3 + auto-gzip) ..."

  key_path = "/tmp/dm_p29_key.pem"
  cert_path = "/tmp/dm_p29_cert.pem"
  _ = fs.remove_file(key_path)
  _ = fs.remove_file(cert_path)
  defer {
    _ = fs.remove_file(key_path)
    _ = fs.remove_file(cert_path)
  }

  cmd = Command.new("openssl")
  cmd.arg!("req")
  cmd.arg!("-x509")
  cmd.arg!("-newkey")
  cmd.arg!("rsa:2048")
  cmd.arg!("-nodes")
  cmd.arg!("-keyout")
  cmd.arg!(key_path)
  cmd.arg!("-out")
  cmd.arg!(cert_path)
  cmd.arg!("-days")
  cmd.arg!("1")
  cmd.arg!("-subj")
  cmd.arg!("/CN=localhost")
  cmd.arg!("-addext")
  cmd.arg!("subjectAltName=DNS:localhost,IP:127.0.0.1")
  out = test.ok!(cmd.output!)
  test.true!(out.success?, "openssl x509 cert generation succeeded")
  test.true!(fs.exists?(key_path), "temp key file exists")
  test.true!(fs.exists?(cert_path), "temp cert file exists")

  listener = test.ok!(TcpListener.bind("127.0.0.1", 0))
  port = test.ok!(listener.local_port)
  test.true!(port > 0, "ephemeral loopback port allocated")

  # Large repetitive JSON payload so gzip compresses well and tests real decompression
  payload = "{\"service\":\"demantoid-https\",\"tls\":\"1.3\",\"compression\":\"gzip\",\"msg\":\"Hello verified zero-GC TLS 1.3 + automatic gzip decompression! Hello verified zero-GC TLS 1.3 + automatic gzip decompression!\"}"

  server_proto = task_scope do |s|
    srv_task = s.spawn { https_server_worker(mut listener, cert_path, key_path, payload) }

    tls_cfg = TlsConfig.default("localhost")
    tls_cfg.with_ca_file!(cert_path)
    tls_cfg.with_min_version!(0x0304_u16) # Require TLS 1.3!

    client = HttpClient.new
    client.with_timeout!(5000)
    client.with_tls_config!(tls_cfg)

    resp = test.ok!(client.get("https://127.0.0.1:#{port}/api"))
    test.eq!(resp.status, 200)
    test.eq!(resp.header("Content-Encoding"), "gzip".to_string)
    test.eq!(resp.header("X-Tls-Version"), "TLSv1.3".to_string)
    test.eq!(resp.body_str, payload.to_string)

    srv_task.join
  end

  proto = test.ok!(server_proto)
  test.eq!(proto, "TLSv1.3".to_string)
  listener.close!
  puts "        PASS (negotiated #{proto} on 127.0.0.1:#{port}, gzip auto-decompressed #{payload.size}B)"
end

def test_modern_crypto_handshake_and_aead
  puts "  [2/3] Testing Ed25519 sign/verify + X25519 key agreement + AES-256-GCM AEAD ..."

  # 1. X25519 ephemeral Diffie-Hellman key agreement
  alice_priv = random_fixed32
  bob_priv = random_fixed32
  alice_pub = crypto.x25519_public_key(alice_priv)
  bob_pub = crypto.x25519_public_key(bob_priv)
  shared_alice = crypto.x25519(alice_priv, bob_pub)
  shared_bob = crypto.x25519(bob_priv, alice_pub)
  test.true!(crypto.ct_eq_fixed32?(shared_alice, shared_bob), "X25519 shared secrets match")

  # 2. Ed25519 identity signature over Alice's ephemeral public key + transcript
  ed_seed = random_fixed32
  ed_pub = crypto.ed25519_public_key(ed_seed)
  transcript = "demantoid-p29-handshake:#{crypto.fixed32_to_hex(alice_pub)}"
  sig = crypto.ed25519_sign(ed_seed, transcript.as_bytes)
  test.true!(crypto.ed25519_verify(ed_pub, transcript.as_bytes, sig), "Ed25519 signature verifies")
  test.false!(crypto.ed25519_verify(ed_pub, "tampered-transcript".as_bytes, sig), "Ed25519 rejects tampered msg")

  # 3. Derive AES-256-GCM session key from X25519 shared secret via HKDF-SHA256 & encrypt/decrypt
  k_bytes = crypto.hkdf_sha256("p29-salt".as_bytes, crypto.fixed32_to_hex(shared_alice).as_bytes, "aes256-gcm-key".as_bytes, 32)
  aes_key: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    aes_key[i] = k_bytes[i]
    i += 1
  end
  nonce = random_fixed12
  aad = "https://localhost/api"
  secret_msg = "Authenticated secret payload protected by X25519 + Ed25519 + AES-256-GCM!"

  sealed = crypto.aes256_gcm_encrypt(aes_key, nonce, aad.as_bytes, secret_msg.as_bytes)
  opened = test.ok!(crypto.aes256_gcm_decrypt(aes_key, nonce, aad.as_bytes, sealed.ciphertext.as_bytes, sealed.tag))
  test.eq!(bytes_to_str(opened), secret_msg.to_string)
  test.true!(crypto.aes256_gcm_decrypt(aes_key, nonce, "wrong-aad".as_bytes, sealed.ciphertext.as_bytes, sealed.tag).err?, "AES-256-GCM rejects tampered AAD")

  crypto.zeroize_fixed32!(mut alice_priv)
  crypto.zeroize_fixed32!(mut bob_priv)
  crypto.zeroize_fixed32!(mut aes_key)
  puts "        PASS"
end

def test_sqlite_null_and_blob_roundtrip
  puts "  [3/3] Testing SQLite SqlValue::Null vs 'NULL' & binary SqlValue::Blob roundtrip ..."

  db = test.ok!(SqliteDb.open_memory)
  _ = test.ok!(db.exec!("CREATE TABLE vault (id INTEGER PRIMARY KEY, tag TEXT, payload BLOB)"))

  # Prepare binary blob containing embedded NUL bytes and high bytes
  raw_blob = Array[UInt8].new
  raw_blob.push!(0x00_u8)
  raw_blob.push!(0x1F_u8)
  raw_blob.push!(0x8B_u8)
  raw_blob.push!(0x00_u8)
  raw_blob.push!(0xFF_u8)
  raw_blob.push!(0x42_u8)

  stmt = test.ok!(db.prepare("INSERT INTO vault (tag, payload) VALUES (?, ?)"))
  test.true!(stmt.bind_null!(1).ok?, "bind_null!(1)")
  test.true!(stmt.bind_blob!(2, raw_blob.as_bytes).ok?, "bind_blob!(2)")
  test.eq!(test.ok!(stmt.exec_step!), 1)

  test.true!(stmt.reset!.ok?, "stmt.reset!")
  test.true!(stmt.clear_bindings!.ok?, "stmt.clear_bindings!")
  test.true!(stmt.bind_text!(1, "NULL").ok?, "bind_text!(1, 'NULL')")
  test.true!(stmt.bind_null!(2).ok?, "bind_null!(2)")
  test.eq!(test.ok!(stmt.exec_step!), 1)
  stmt.close!

  rows = test.ok!(db.query_sql!("SELECT id, tag, payload FROM vault ORDER BY id ASC"))
  test.eq!(rows.size.to_i64, 2)

  # Row 0: SqlValue::Null + exact 6-byte Blob
  test.true!(rows[0].is_null?(1), "row 0 tag is SQL NULL")
  match test.some!(rows[0].get_by_name("tag"))
    when SqlValue::Null then test.true!(true, "SqlValue::Null matched")
    when _ then test.true!(false, "expected SqlValue::Null")
  end
  got_blob = test.some!(rows[0].get_blob(2))
  test.eq!(got_blob.size.to_i64, 6)
  test.true!(crypto.ct_eq?(got_blob.as_bytes, raw_blob.as_bytes), "SQLite Blob matches byte-for-byte including NULs")

  # Row 1: literal string "NULL" (NOT SqlValue::Null) + NULL blob
  test.false!(rows[1].is_null?(1), "row 1 tag is literal text 'NULL', not SQL NULL")
  test.eq!(test.some!(rows[1].get_text(1)), "NULL".to_string)
  test.true!(rows[1].is_null?(2), "row 1 payload is SQL NULL")

  puts "        PASS"
end

def main -> Int64
  puts "=== Program 29: Flagship Showcase (HTTPS TLS 1.3 + Auto-Gzip, Ed25519/X25519/AES-GCM, SQLite Blob/Null) ==="
  test_https_tls13_and_auto_gzip
  test_modern_crypto_handshake_and_aead
  test_sqlite_null_and_blob_roundtrip
  puts "ALL PROGRAM 29 FLAGSHIP SHOWCASE TESTS PASSED!"
  0
end
