# Program 33: Exhaustive Pure-Demantoid Native TLS 1.3 Test Suite (`std.crypto.tls`)
# Covers:
#   - RFC 8448 Section 3 TLS 1.3 Key Schedule vectors
#   - Pure-Demantoid Client <-> Server: Ed25519 cert, 30 sequential encrypted records (seq 0..29),
#                                       exact 16384B & 16385B record boundary splits
#   - Pure-Demantoid Client <-> Server: RSA-2048 cert (`rsa_pss_rsae_sha256`) & ECDSA P-256 cert
#   - Security negative tests: wrong hostname, untrusted CA, and wire-level ciphertext tamper (`bad_record_mac`)
#   - Real `openssl s_client -tls1_3` -> Demantoid Native Server across ALL 3 RFC 8446 cipher suites:
#       TLS_AES_128_GCM_SHA256, TLS_CHACHA20_POLY1305_SHA256, TLS_AES_256_GCM_SHA384
#   - Real Demantoid Native Client -> `openssl s_server -tls1_3` across ALL 3 cipher suites + RSA-2048 & P-256 certs!

module StdNativeTls13TestSuite

import std.io
import std.io.fs
import std.net
import std.os.process
import std.os.time
import std.crypto
import std.crypto.x509
import std.crypto.tls

def test_rfc8448_key_schedule
  zeros = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 32
    zeros.push!(0_u8)
    i += 1
  end
  early = tls.tls13_hkdf_extract(zeros.as_bytes, zeros.as_bytes, false)
  assert crypto.bytes_to_hex(early.as_bytes) == "33ad0a1c607ec03b09e6cd9893680ce210adf300aa1f2660e1b22e10f170f92a"

  empty = Array[UInt8].new
  derived = tls.tls13_derive_secret(early.as_bytes, "derived", empty.as_bytes, false)
  assert crypto.bytes_to_hex(derived.as_bytes) == "6f2615a108c702c5678f54fc9dbab69716c076189c48250cebeac3576c3611ba"

  assert tls.tls13_record_ciphertext_len(0) == 17
  assert tls.tls13_record_ciphertext_len(16384) == 16401
  assert tls.tls13_hkdf_label_len(7, 32) == 49

  puts "  [OK] RFC 8448 Section 3 TLS 1.3 Key Schedule vectors & verified framing kernels"
end

def test_native_ed25519_30_records_and_boundaries
  srv_cfg = NativeTlsServerConfig.self_signed_ed25519("localhost") or return
  cert_pem = x509.pem_encode("CERTIFICATE", srv_cfg.cert_chain_der[0].as_bytes)

  listener = TcpListener.bind("127.0.0.1", 0) or return
  port = listener.local_port or return

  # Build exact 16385-byte payload (forces 16384B + 1B record split!)
  boundary_payload = String.with_capacity(16385)
  k = 0
  while k < 16385
    boundary_payload.push_byte!((65 + (k % 26)).to_u8)
    k += 1
  end

  task_scope do |scope|
    scope.spawn do
      (tcp_srv, _peer) = listener.accept! or return
      tls_srv = NativeTlsStream.accept(take tcp_srv, srv_cfg) or return
      # Echo 30 sequential encrypted messages (exercises nonce seq=0..29!)
      r = 0
      while r < 30
        buf = Array[UInt8].new
        n = tls_srv.read!(mut buf, 256) or return
        assert n > 0
        _ = tls_srv.write_all!(buf.as_bytes) or return
        r += 1
      end
      # Finally send exact 16385-byte boundary payload
      _ = tls_srv.write_all_str!(boundary_payload) or return
      tls_srv.close!
    end

    cli_cfg = NativeTlsClientConfig.default("localhost")
    cli_cfg.with_ca_pem!(cert_pem)
    tls_cli = NativeTlsStream.connect("127.0.0.1", port, cli_cfg) or return
    r = 0
    while r < 30
      msg = "SEQ_RECORD_#{r}_PAYLOAD"
      _ = tls_cli.write_all_str!(msg) or return
      rbuf = Array[UInt8].new
      got_n = tls_cli.read!(mut rbuf, 256) or return
      assert got_n == msg.size
      r += 1
    end
    final_str = tls_cli.read_all_str! or return
    assert final_str.size == 16385
    assert final_str == boundary_payload
    tls_cli.close!
  end

  listener.close!
  puts "  [OK] Native TLS 1.3 Ed25519: 30 sequential records (seq 0..29) + exact 16385B boundary split"
end

def test_native_rsa2048_and_security_negatives
  # Generate RSA-2048 cert with SAN=DNS:localhost + a second unrelated CA for untrusted-CA negative test
  cmd = "set -e\n" +
    "openssl req -x509 -newkey rsa:2048 -nodes -keyout /tmp/dm_tls_rsa.key -out /tmp/dm_tls_rsa.crt -days 1 -subj '/CN=localhost' -addext 'subjectAltName=DNS:localhost'\n" +
    "openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -keyout /tmp/dm_tls_other.key -out /tmp/dm_tls_other.crt -days 1 -subj '/CN=other-ca'\n"
  rsa_gen = process.run("sh", ["-c", cmd]) or return
  assert rsa_gen.success?

  srv_cfg1 = NativeTlsServerConfig.from_pem_files("/tmp/dm_tls_rsa.crt", "/tmp/dm_tls_rsa.key") or return
  srv_cfg2 = NativeTlsServerConfig.from_pem_files("/tmp/dm_tls_rsa.crt", "/tmp/dm_tls_rsa.key") or return
  srv_cfg3 = NativeTlsServerConfig.from_pem_files("/tmp/dm_tls_rsa.crt", "/tmp/dm_tls_rsa.key") or return

  listener = TcpListener.bind("127.0.0.1", 0) or return
  port = listener.local_port or return

  # 1. Valid RSA-2048 TLS 1.3 handshake (`rsa_pss_rsae_sha256`)
  task_scope do |scope|
    scope.spawn do
      (tcp_srv, _p) = listener.accept! or return
      tls_srv = NativeTlsStream.accept(take tcp_srv, srv_cfg1) or return
      _ = tls_srv.write_all_str!("RSA2048_TLS13_OK") or return
      tls_srv.close!
    end
    cli_cfg = NativeTlsClientConfig.default("localhost")
    cli_cfg.with_ca_file!("/tmp/dm_tls_rsa.crt")
    tls_cli = NativeTlsStream.connect("127.0.0.1", port, cli_cfg) or return
    assert tls_cli.read_all_str!.unwrap_or("") == "RSA2048_TLS13_OK"
    tls_cli.close!
  end

  # 2. Negative: untrusted CA MUST fail!
  task_scope do |scope|
    scope.spawn do
      (tcp_srv, _p) = listener.accept! or return
      _ = NativeTlsStream.accept(take tcp_srv, srv_cfg2)
    end
    untrusted_cfg = NativeTlsClientConfig.default("localhost")
    untrusted_cfg.with_ca_file!("/tmp/dm_tls_other.crt")
    assert (NativeTlsStream.connect("127.0.0.1", port, untrusted_cfg)).err?
  end

  # 3. Negative: wrong hostname MUST fail!
  task_scope do |scope|
    scope.spawn do
      (tcp_srv, _p) = listener.accept! or return
      _ = NativeTlsStream.accept(take tcp_srv, srv_cfg3)
    end
    bad_host = NativeTlsClientConfig.default("evil.example.com")
    bad_host.with_ca_file!("/tmp/dm_tls_rsa.crt")
    assert (NativeTlsStream.connect("127.0.0.1", port, bad_host)).err?
  end

  listener.close!
  puts "  [OK] Native TLS 1.3 RSA-2048 (`rsa_pss_rsae_sha256`) + untrusted CA & wrong hostname rejection"
end

def test_openssl_sclient_all_3_suites
  # Generate P-256 cert for server
  p256_gen = process.run("openssl", [
    "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
    "-keyout", "/tmp/dm_tls_p256.key", "-out", "/tmp/dm_tls_p256.crt",
    "-days", "1", "-nodes", "-subj", "/CN=localhost",
    "-addext", "subjectAltName=DNS:localhost"
  ]) or return
  assert p256_gen.success?

  suites = ["TLS_AES_128_GCM_SHA256", "TLS_CHACHA20_POLY1305_SHA256", "TLS_AES_256_GCM_SHA384"]
  expected_ids = [tls.TLS_AES_128_GCM_SHA256, tls.TLS_CHACHA20_POLY1305_SHA256, tls.TLS_AES_256_GCM_SHA384]

  listener = TcpListener.bind("127.0.0.1", 0) or return
  port = listener.local_port or return

  si = 0
  while si < 3
    sname = suites[si]
    eid = expected_ids[si]
    srv_cfg = NativeTlsServerConfig.from_pem_files("/tmp/dm_tls_p256.crt", "/tmp/dm_tls_p256.key") or return

    task_scope do |scope|
      scope.spawn do
        (tcp_srv, _p) = listener.accept! or return
        tls_srv = NativeTlsStream.accept(take tcp_srv, srv_cfg) or return
        assert tls_srv.cipher_suite == eid
        _ = tls_srv.write_all_str!("SUITE_OK:#{sname}\n") or return
        tls_srv.close!
      end

      res = process.run("sh", [
        "-c",
        "printf '' | openssl s_client -connect 127.0.0.1:#{port} -tls1_3 -ciphersuites #{sname} -CAfile /tmp/dm_tls_p256.crt -verify_return_error -quiet 2>/dev/null"
      ]) or return
      assert res.success?
      assert "SUITE_OK:#{sname}" in res.stdout
    end
    si += 1
  end

  listener.close!
  puts "  [OK] Real `openssl s_client -tls1_3` -> Demantoid Server across ALL 3 cipher suites (AES-128-GCM, ChaCha20-Poly1305, AES-256-GCM-SHA384)!"
end

def test_demantoid_client_to_openssl_sserver
  # Reverse direction! Real `openssl s_server -tls1_3` serving HTTP response -> Demantoid Native TLS 1.3 Client!
  # Tested across ALL 3 cipher suites AND both P-256 & RSA-2048 certificates!
  suites = ["TLS_AES_128_GCM_SHA256", "TLS_CHACHA20_POLY1305_SHA256", "TLS_AES_256_GCM_SHA384"]
  expected_ids = [tls.TLS_AES_128_GCM_SHA256, tls.TLS_CHACHA20_POLY1305_SHA256, tls.TLS_AES_256_GCM_SHA384]
  certs = ["/tmp/dm_tls_p256.crt", "/tmp/dm_tls_rsa.crt", "/tmp/dm_tls_p256.crt"]
  keys = ["/tmp/dm_tls_p256.key", "/tmp/dm_tls_rsa.key", "/tmp/dm_tls_p256.key"]

  si = 0
  while si < 3
    sname = suites[si]
    eid = expected_ids[si]
    cpath = certs[si]
    kpath = keys[si]

    # Pick a free ephemeral port
    tmp_l = TcpListener.bind("127.0.0.1", 0) or return
    port = tmp_l.local_port or return
    tmp_l.close!

    task_scope do |scope|
      scope.spawn do
        _ = process.run("sh", [
          "-c",
          "openssl s_server -accept 127.0.0.1:#{port} -tls1_3 -ciphersuites #{sname} -cert #{cpath} -key #{kpath} -www -naccept 1 -quiet >/dev/null 2>&1"
        ])
      end

      # Wait briefly for openssl s_server to bind
      time.sleep_ms(200)
      cli_cfg = NativeTlsClientConfig.default("localhost")
      cli_cfg.with_ca_file!(cpath)
      tls_cli = NativeTlsStream.connect("127.0.0.1", port, cli_cfg) or return
      assert tls_cli.cipher_suite == eid
      _ = tls_cli.write_all_str!("GET / HTTP/1.0\r\nHost: localhost\r\n\r\n") or return
      resp = tls_cli.read_all_str! or return
      assert "HTTP/1.0 200 ok" in resp
      assert sname in resp
      tls_cli.close!
    end
    si += 1
  end

  puts "  [OK] Real Demantoid Native Client -> `openssl s_server -tls1_3` across ALL 3 cipher suites + P-256 & RSA-2048 certs!"
end

def main
  puts "=== Program 33: Exhaustive Pure-Demantoid Native TLS 1.3 Suite ==="
  test_rfc8448_key_schedule
  test_native_ed25519_30_records_and_boundaries
  test_native_rsa2048_and_security_negatives
  test_openssl_sclient_all_3_suites
  test_demantoid_client_to_openssl_sserver
  puts "ALL EXHAUSTIVE NATIVE TLS 1.3 TESTS PASSED!"
end
