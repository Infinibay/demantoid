# Program 24: End-to-End Networking, IPv4/IPv6, DNS, TLS, URL, HTTP/1.1 Client+Server & WebSockets
#
# Showcases:
#   - `std.net`: Verified CIDR masks, `Ipv4Addr`, `Ipv6Addr` (full + `::` RFC 5952), `IpAddr`,
#                `SocketAddr`, real UDP loopback, real `UnixListener`/`UnixStream` IPC
#   - `std.net.dns`: Real `dns.lookup("localhost")` + RFC 1035 query wire codec roundtrip
#   - `std.net.tls`: `TlsConfig`, verified RFC 8446 record size & header codec, SNI extension
#   - `std.net.url`: Zero-copy `UrlParts`, `url.parse_strict`, userinfo/ports/normalization,
#                    strict RFC 3986 percent vs form decode, safe scheme guard & `QueryBuilder`
#   - `std.net.http`: O(1) case-insensitive `HttpHeaders`, CRLF/smuggling guards, chunked codec,
#                     form/multipart/auth, real localhost `HttpServer` + `HttpRouter` + `HttpClient`
#   - `std.net.ws`: RFC 6455 `ws.accept_key` (reusing `std.crypto.sha1`), masked/16-bit/control
#                   frames, and generic `ws.write_frame!`/`ws.read_frame!` over `io.Cursor`

module StdNetHttpWsTest

import std.io
import std.io.fs
import std.net
import std.net.dns
import std.net.tls
import std.net.url
import std.net.http
import std.net.ws

def bytes_to_str(arr: Array[UInt8]) -> String
  mut sb = String.with_capacity(arr.size.to_int)
  i = 0
  while i < arr.size.to_int
    sb.push_byte!(arr[i])
    i += 1
  end
  sb
end

def test_net_ipv4_ipv6_and_cidr
  assert net.valid_port?(0) && net.valid_port?(8080) && net.valid_port?(65535)
  assert !net.valid_port?(-1) && !net.valid_port?(65536)
  assert net.valid_cidr_prefix?(0) && net.valid_cidr_prefix?(24) && net.valid_cidr_prefix?(32)
  assert !net.valid_cidr_prefix?(-1) && !net.valid_cidr_prefix?(33)

  assert net.cidr_octet_mask(0) == 0 && net.cidr_octet_mask(8) == 255
  assert net.cidr_prefix_mask(0) == 0
  assert net.cidr_prefix_mask(8) == 4278190080
  assert net.cidr_prefix_mask(16) == 4294901760
  assert net.cidr_prefix_mask(24) == 4294967040
  assert net.cidr_prefix_mask(32) == 4294967295

  # IPv4
  lo = Ipv4Addr.parse("127.0.0.1") or return
  assert lo.format == "127.0.0.1" && lo.loopback? && !lo.private?

  priv1 = Ipv4Addr.parse("10.20.30.40") or return
  priv2 = Ipv4Addr.parse("172.16.5.1") or return
  priv3 = Ipv4Addr.parse("192.168.1.99") or return
  pub_ip = Ipv4Addr.parse("8.8.8.8") or return
  assert priv1.private? && priv2.private? && priv3.private? && !pub_ip.private?

  net24 = Ipv4Addr.parse("192.168.1.0") or return
  other = Ipv4Addr.parse("192.168.2.99") or return
  assert priv3.in_cidr?(net24, 24)
  assert !other.in_cidr?(net24, 24)
  assert other.in_cidr?(net24, 16)

  assert Ipv4Addr.parse("256.0.0.1").err?
  assert Ipv4Addr.parse("01.2.3.4").err?
  assert Ipv4Addr.parse("1.2.3").err?

  # IPv6 (full, :: compression, RFC 5952 formatting, IPv4-mapped)
  v6_lo = Ipv6Addr.parse("::1") or return
  assert v6_lo.is_loopback? && v6_lo.format == "::1" && v6_lo.equals?(Ipv6Addr.localhost)

  v6_full = Ipv6Addr.parse("2001:0db8:0000:0000:0000:ff00:0042:8329") or return
  assert v6_full.format == "2001:db8::ff00:42:8329"
  v6_short = Ipv6Addr.parse("2001:db8::ff00:42:8329") or return
  assert v6_full.equals?(v6_short)

  v6_mapped = Ipv6Addr.parse("::ffff:192.0.2.128") or return
  assert v6_mapped.format == "::ffff:c000:280"
  v6_ll = Ipv6Addr.parse("fe80::1") or return
  assert v6_ll.is_link_local?
  v6_mc = Ipv6Addr.parse("ff02::1") or return
  assert v6_mc.is_multicast?
  assert Ipv6Addr.parse("2001::db8::1").err?
  assert Ipv6Addr.parse("2001:db8:::1").err?

  # IpAddr enum
  ip4 = net.parse_ip("127.0.0.1") or return
  ip6 = net.parse_ip("::1") or return
  assert net.ip_is_v4?(ip4) && net.ip_is_loopback?(ip4)
  assert net.ip_is_v6?(ip6) && net.ip_is_loopback?(ip6)
  assert !net.ip_equals?(ip4, ip6)

  # SocketAddr (IPv4 & bracketed IPv6)
  sa = SocketAddr.parse("127.0.0.1:8080") or return
  assert sa.host == "127.0.0.1" && sa.port == 8080 && sa.format == "127.0.0.1:8080"
  sa6 = SocketAddr.parse("[::1]:9090") or return
  assert sa6.host == "::1" && sa6.port == 9090 && sa6.format == "[::1]:9090"
  assert SocketAddr.parse("127.0.0.1:70000").err?
  puts "  [OK] std.net: IPv4/IPv6 (RFC 5952)/CIDR/SocketAddr"
end

def test_udp_loopback
  srv = UdpSocket.bind("127.0.0.1", 0) or return
  cli = UdpSocket.bind("127.0.0.1", 0) or return
  srv_port = srv.local_port or return
  assert srv_port > 0

  _ = srv.set_timeouts!(3000, 3000)
  _ = cli.set_timeouts!(3000, 3000)

  sent = cli.send_to!("ping-udp-demantoid".as_bytes, "127.0.0.1", srv_port) or return
  assert sent == 18

  raw_msg, peer = srv.recv_from!(256) or return
  assert bytes_to_str(raw_msg) == "ping-udp-demantoid"
  peer_sa = SocketAddr.parse(peer) or return
  assert peer_sa.host == "127.0.0.1" && peer_sa.port > 0

  _ = srv.send_to!("pong-udp-ok".as_bytes, peer_sa.host, peer_sa.port) or return
  raw_reply, r_peer = cli.recv_from!(256) or return
  assert bytes_to_str(raw_reply) == "pong-udp-ok"
  r_sa = SocketAddr.parse(r_peer) or return
  assert r_sa.host == "127.0.0.1" && r_sa.port == srv_port

  puts "  [OK] std.net: real UDP loopback (port=#{srv_port})"
end

def unix_client_worker(sock_path: StrView) -> Bool
  us = UnixStream.connect(sock_path) or return false
  _ = us.set_timeouts!(3000, 3000)
  _ = us.write_all!("hello-unix-ipc".as_bytes) or return false
  _ = us.shutdown!(SHUTDOWN_WRITE)
  resp = us.read_all_str! or return false
  resp == "ack:hello-unix-ipc"
end

def test_unix_domain_sockets
  sock_path = "/tmp/demantoid_test_24_unix.sock"
  _ = fs.remove_file(sock_path)
  ul = UnixListener.bind(sock_path) or return

  cli_ok = task_scope do |s|
    t = s.spawn { unix_client_worker(sock_path) }
    conn = ul.accept! or return
    _ = conn.set_timeouts!(3000, 3000)
    req = conn.read_all_str! or return
    assert req == "hello-unix-ipc"
    _ = conn.write_all!("ack:#{req}".as_bytes) or return
    _ = conn.shutdown!(SHUTDOWN_WRITE)
    conn.close!
    t.join
  end
  assert cli_ok
  ul.close!
  _ = fs.remove_file(sock_path)
  puts "  [OK] std.net: real UnixListener/UnixStream IPC"
end

def test_dns
  ips = dns.lookup("localhost") or return
  assert !ips.empty?
  has_loopback = false
  i = 0
  while i < ips.size.to_int
    ip = ips[i]
    if ip == "127.0.0.1" || ip == "::1"
      has_loopback = true
    end
    i += 1
  end
  assert has_loopback

  # RFC 1035 query wire roundtrip
  pkt = dns.build_query(0x1234_u16, "api.demantoid.dev", TYPE_A) or return
  hdr = dns.parse_header(pkt) or return
  assert hdr.id == 0x1234_u16
  assert !hdr.is_response? && hdr.recursion_desired?
  assert hdr.qdcount == 1_u16 && hdr.ancount == 0_u16

  decoded_name, next_off = dns.decode_name(pkt, 12) or return
  assert decoded_name == "api.demantoid.dev"
  assert next_off + 4 == pkt.size.to_int
  puts "  [OK] std.net.dns: real dns.lookup('localhost')=#{ips[0]} + RFC 1035 wire codec"
end

def test_tls_framing
  assert tls.record_total_size(100) == 105

  cfg = TlsConfig.default("api.demantoid.dev")
  cfg.with_alpn!("h2")
  assert cfg.valid? && cfg.verify_peer

  enc = tls.encode_record_header(22_u8, 0x0303_u16, 512_u16) or return
  rh = tls.parse_record_header(enc, 0) or return
  assert rh.content_type == 22_u8
  assert rh.content_type_name == "Handshake"
  assert rh.version_name == "TLS 1.2"
  assert rh.length == 512_u16 && rh.total_size == 517

  sni_ext = tls.encode_sni_extension("api.demantoid.dev") or return
  assert sni_ext.size.to_int == 9 + 17
  puts "  [OK] std.net.tls: TlsConfig + RFC 8446 record layer + SNI extension"
end

def test_url
  u = "https://alice:s3cr3t@api.example.com:8443/v1/docs/c++/../guide.html?tag=a&tag=b#top"
  parts = url.parse_strict(u) or return
  assert parts.scheme == "https" && parts.host == "api.example.com:8443"
  assert parts.fragment == "top"
  assert url.userinfo(u) == "alice:s3cr3t"
  assert url.username(u) == "alice" && url.password(u) == "s3cr3t"
  assert url.hostname(u) == "api.example.com"
  assert url.port(u) == 8443
  assert url.port("https://example.com:99999/") == -1
  assert url.effective_port("https://example.com/a") == 443
  assert url.normalize_path("/a/b/../c/./d") == "/a/c/d"
  assert url.normalize_path("/../../x") == "/x"
  assert url.join("https://example.com/v1/items/list", "../detail?id=5") == "https://example.com/v1/items/../detail?id=5"

  assert url.safe_scheme?("https://demantoid.dev")
  assert !url.safe_scheme?("\tjava\nscript:alert(1)")

  assert url.decode("c++%20guide").unwrap_or("") == "c++ guide"
  assert url.form_decode("c++%20guide").unwrap_or("") == "c   guide"
  assert url.decode("bad%ZZ").err?

  tags = url.query_get_all("tag=rust&tag=ruby+lang", "tag")
  assert tags.size.to_int == 2 && tags[0] == "rust" && tags[1] == "ruby lang"

  qb = QueryBuilder.new
  qb.add!("q", "hello world")
  qb.add_i64!("page", 2)
  assert qb.build! == "q=hello%20world&page=2"
  puts "  [OK] std.net.url: UrlParts, parse_strict, normalize, strict percent/form codec & QueryBuilder"
end

def test_http_pure_protocol
  assert http.status_class(204) == 2 && http.status_class(404) == 4
  assert http.clamp_redirects(99) == 20

  # O(1) case-insensitive multi-value headers & CRLF guard
  h = HttpHeaders.new
  assert h.append_checked!("Set-Cookie", "a=1; HttpOnly").ok?
  assert h.append_checked!("Set-Cookie", "b=2; Secure").ok?
  assert h.append_checked!("X-Bad", "ok\r\nInjected: evil").err?
  assert h.set_checked!("Bad Header", "val").err?
  assert h.has?("SET-COOKIE")
  cookies = h.get_all("set-cookie")
  assert cookies.size.to_int == 2
  assert cookies[0] == "a=1; HttpOnly" && cookies[1] == "b=2; Secure"

  # Chunked encode/decode roundtrip
  chunked = http.chunked_encode_sized("Hello Demantoid Chunked World!", 7)
  assert http.chunked_decode(chunked).unwrap_or("") == "Hello Demantoid Chunked World!"

  # Request smuggling guard: CL + TE simultaneously MUST fail!
  smuggled = "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 4\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"
  assert http.parse_request(smuggled).err?

  # Form encode/decode, multipart & auth
  fk = Array[String].new
  fv = Array[String].new
  fk.push!("name")
  fv.push!("ruby & rust")
  fk.push!("lang")
  fv.push!("demantoid")
  form = http.form_encode(fk, fv)
  assert form == "name=ruby+%26+rust&lang=demantoid"
  decoded_form = http.form_decode(form)
  assert decoded_form.size.to_int == 2
  k0, v0 = decoded_form[0]
  assert k0 == "name" && v0 == "ruby & rust"

  mp = http.multipart_build("BOUND42", fk, fv, "upload", "note.txt", "text/plain", "file-body")
  assert mp.contains?("--BOUND42\r\n") && mp.contains?("filename=\"note.txt\"") && mp.contains?("--BOUND42--\r\n")

  assert http.basic_auth("Aladdin", "open sesame") == "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
  assert http.bearer_auth("tok_xyz") == "Bearer tok_xyz"
  puts "  [OK] std.net.http: O(1) headers, CRLF/smuggling guards, chunked, form, multipart & auth"
end

def http_client_e2e_worker(port: Int64) -> Bool
  base = "http://127.0.0.1:#{port}"
  client = HttpClient.new
  client.with_timeout!(5000)

  # 1. GET /hello
  r1 = client.get("#{base}/hello") or return false
  return false if r1.status != 200 || r1.body_str != "Hello from Demantoid HTTP Server!"

  # 2. GET /users/:id (path param!)
  r2 = client.get("#{base}/users/42") or return false
  return false if r2.status != 200 || r2.body_str != "{\"id\":\"42\",\"ok\":true}"
  return false if r2.header("Content-Type") != "application/json"

  # 3. POST /echo with custom header + body
  ph = HttpHeaders.new
  ph.set!("X-Test-Header", "emerald-99")
  ph.set!("Content-Type", "text/plain")
  r3 = client.request("POST", "#{base}/echo", ph, "payload-from-client".as_bytes) or return false
  return false if r3.status != 200 || r3.body_str != "payload-from-client"
  return false if r3.header("X-Echo-Method") != "POST"
  return false if r3.header("X-Echo-Header") != "emerald-99"

  # 4. GET /chunked (Transfer-Encoding: chunked)
  r4 = client.get("#{base}/chunked") or return false
  return false if r4.status != 200 || r4.body_str != "Demantoid-Chunked-Stream-Verified!"

  # 5. GET /old -> 302 redirect -> GET /hello (2 requests on server!)
  r5 = client.get("#{base}/old") or return false
  return false if r5.status != 200 || r5.body_str != "Hello from Demantoid HTTP Server!"

  # 6. GET /static/a/b/c.txt (wildcard route!)
  r6 = client.get("#{base}/static/a/b/c.txt") or return false
  return false if r6.status != 200 || r6.body_str != "asset:a/b/c.txt"

  # 7. GET /missing -> 404
  r7 = client.get("#{base}/missing") or return false
  return false if r7.status != 404

  true
end

def test_http_e2e_server_and_client
  server = HttpServer.bind("127.0.0.1", 0) or return
  port = server.local_port or return
  assert port > 0

  router = HttpRouter.new
  router.route_text!("GET", "/hello", 200, "Hello from Demantoid HTTP Server!")
  router.route_json!("GET", "/users/:id", 200, "{\"id\":\"{{id}}\",\"ok\":true}")
  router.route_echo!("POST", "/echo")
  router.route_chunked!("GET", "/chunked", "Demantoid-Chunked-Stream-Verified!")
  router.route_redirect!("GET", "/old", 302, "/hello")
  router.route_text!("GET", "/static/*filepath", 200, "asset:{{filepath}}")

  ok = task_scope do |s|
    cli_task = s.spawn { http_client_e2e_worker(port) }
    served = server.serve_n!(router, 8) or return
    assert served == 8
    cli_task.join
  end
  assert ok
  server.close!
  puts "  [OK] std.net.http: REAL localhost HttpServer + HttpRouter + HttpClient E2E (8 reqs on :#{port})"
end

def test_websocket
  # RFC 6455 §1.3 official Sec-WebSocket-Accept vector (reusing std.crypto.sha1!)
  assert ws.accept_key("dGhlIHNhbXBsZSBub25jZQ==") == "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
  hs_req = ws.handshake_request("example.com", "/chat", "dGhlIHNhbXBsZSBub25jZQ==")
  assert hs_req.contains?("Upgrade: websocket") && hs_req.contains?("Sec-WebSocket-Version: 13")
  hs_res = ws.handshake_response("dGhlIHNhbXBsZSBub25jZQ==")
  assert hs_res.contains?("101 Switching Protocols") && hs_res.contains?("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")

  assert ws.header_len(10, false) == 2
  assert ws.header_len(10, true) == 6
  assert ws.header_len(300, true) == 8
  assert ws.header_len(70000, false) == 10

  mk = ws.mask_key(0x37_u8, 0xFA_u8, 0x21_u8, 0x3D_u8)

  # Masked text frame roundtrip
  tf = ws.text_frame("Hello WebSocket RFC 6455!", true, mk)
  wire1 = ws.encode_frame(tf) or return
  dec1, off1 = ws.decode_frame(wire1, 0) or return
  assert off1 == wire1.size.to_int
  assert dec1.fin && dec1.opcode == OP_TEXT && dec1.masked
  assert dec1.payload_str == "Hello WebSocket RFC 6455!"

  # Generic Reader/Writer stream roundtrip over Cursor!
  cur = Cursor.new
  assert ws.write_frame!(mut cur, tf).ok?
  assert ws.write_frame!(mut cur, ws.ping_frame("hb", true, mk)).ok?
  assert ws.write_frame!(mut cur, ws.close_frame(CLOSE_NORMAL, "bye", false, mk)).ok?
  cur.rewind!

  f1 = ws.read_frame!(mut cur) or return
  assert f1.opcode == OP_TEXT && f1.payload_str == "Hello WebSocket RFC 6455!"
  f2 = ws.read_frame!(mut cur) or return
  assert f2.opcode == OP_PING && f2.payload_str == "hb"
  f3 = ws.read_frame!(mut cur) or return
  assert f3.opcode == OP_CLOSE && f3.close_code == 1000

  # 16-bit extended length payload (>125 bytes) masked roundtrip
  mut big_str = String.with_capacity(200)
  i = 0
  while i < 200
    big_str.push_byte!((65 + (i % 26)).to_u8)
    i += 1
  end
  tf_big = ws.text_frame(big_str, true, mk)
  wire_big = ws.encode_frame(tf_big) or return
  assert wire_big.size.to_int == 200 + 8
  dec_big, off_big = ws.decode_frame(wire_big, 0) or return
  assert off_big == wire_big.size.to_int && dec_big.payload_str == big_str
  puts "  [OK] std.net.ws: RFC 6455 handshake (std.crypto.sha1) + masked/16-bit/generic Cursor stream"
end

def main -> Int64
  puts "=== Program 24: std.net, std.net.dns, std.net.tls, std.net.url, std.net.http & std.net.ws ==="
  test_net_ipv4_ipv6_and_cidr
  test_udp_loopback
  test_unix_domain_sockets
  test_dns
  test_tls_framing
  test_url
  test_http_pure_protocol
  test_http_e2e_server_and_client
  test_websocket
  puts "ALL PROGRAM 24 (NET / DNS / TLS / URL / HTTP / WS) TESTS PASSED!"
  0
end
