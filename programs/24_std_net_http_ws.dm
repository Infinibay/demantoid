# Program 24: Real End-to-End Networking, HTTP/1.1 Client+Server, DNS, TLS, WebSockets, SSE, URL & HTML Sanitizer
#
# Tests:
#   1. std.net: Verified CIDR prefix mask, Ipv4Addr/SocketAddr, real UDP loopback, real UnixListener/UnixStream IPC
#   2. std.dns: Real dns_lookup("localhost") + RFC 1035 query builder/parser roundtrip
#   3. std.tls: TlsConfig, verified RFC 8446 record header encode/parse, SNI extension, TlsClient architecture
#   4. std.http: Real HttpServer on 127.0.0.1:0 + HttpClient inside task_scope (GET, POST, chunked, headers, /users/:id, redirects, 404, smuggling/CRLF rejection, form/multipart/auth)
#   5. std.ws: RFC 6455 Sec-WebSocket-Accept vector + Text/Binary/Ping/Pong/Close masked & 16-bit frame roundtrips
#   6. std.sse: SseEvent multi-line format & stream parse roundtrip
#   7. std.url & std.html upgrades: userinfo, port bounds, dot-segment normalization, percent vs form decode, html_strip_tags, html_sanitize XSS defense, Unicode numeric entities

module StdNetHttpWsTest

import std.net
import std.dns
import std.tls
import std.http
import std.ws
import std.sse
import std.url
import std.html

def test_net_ipv4_and_cidr
  assert net_valid_port?(0) && net_valid_port?(8080) && net_valid_port?(65535)
  assert !net_valid_port?(-1) && !net_valid_port?(65536)
  assert net_valid_cidr_prefix?(0) && net_valid_cidr_prefix?(24) && net_valid_cidr_prefix?(32)
  assert !net_valid_cidr_prefix?(-1) && !net_valid_cidr_prefix?(33)

  assert net_cidr_prefix_mask(0) == 0
  assert net_cidr_prefix_mask(8) == 4278190080
  assert net_cidr_prefix_mask(16) == 4294901760
  assert net_cidr_prefix_mask(24) == 4294967040
  assert net_cidr_prefix_mask(32) == 4294967295

  lo = Ipv4Addr.parse("127.0.0.1").unwrap
  assert lo.format == "127.0.0.1"
  assert lo.loopback? && !lo.private?

  priv1 = Ipv4Addr.parse("10.20.30.40").unwrap
  priv2 = Ipv4Addr.parse("172.16.5.1").unwrap
  priv3 = Ipv4Addr.parse("192.168.1.99").unwrap
  pub_ip = Ipv4Addr.parse("8.8.8.8").unwrap
  assert priv1.private? && priv2.private? && priv3.private? && !pub_ip.private?

  net24 = Ipv4Addr.parse("192.168.1.0").unwrap
  other = Ipv4Addr.parse("192.168.2.99").unwrap
  assert priv3.in_cidr?(net24, 24)
  assert !other.in_cidr?(net24, 24)
  assert other.in_cidr?(net24, 16)

  assert Ipv4Addr.parse("256.0.0.1").err?
  assert Ipv4Addr.parse("01.2.3.4").err?
  assert Ipv4Addr.parse("1.2.3").err?

  sa = SocketAddr.parse("127.0.0.1:8080").unwrap
  assert sa.host == "127.0.0.1" && sa.port == 8080 && sa.format == "127.0.0.1:8080"
  sa6 = SocketAddr.parse("[::1]:9090").unwrap
  assert sa6.host == "::1" && sa6.port == 9090 && sa6.format == "[::1]:9090"
  assert SocketAddr.parse("127.0.0.1:70000").err?
  puts "  [OK] std.net IPv4/CIDR/SocketAddr"
end

def test_udp_loopback
  srv = UdpSocket.bind("127.0.0.1", 0).unwrap
  cli = UdpSocket.bind("127.0.0.1", 0).unwrap
  srv_port = srv.local_port.unwrap
  assert srv_port > 0

  _ = srv.set_timeouts!(3000, 3000)
  _ = cli.set_timeouts!(3000, 3000)

  sent = cli.send_to_str!("ping-udp-demantoid", "127.0.0.1", srv_port).unwrap
  assert sent == 18

  msg, peer_ip, peer_port = srv.recv_from_str!(256).unwrap
  assert msg == "ping-udp-demantoid"
  assert peer_ip == "127.0.0.1"
  assert peer_port > 0

  _ = srv.send_to_str!("pong-udp-ok", peer_ip.as_str, peer_port).unwrap
  reply, r_ip, r_port = cli.recv_from_str!(256).unwrap
  assert reply == "pong-udp-ok"
  assert r_ip == "127.0.0.1"
  assert r_port == srv_port

  puts "  [OK] std.net real UDP loopback (port=#{srv_port})"
end

def unix_client_worker(sock_path: Str) -> Bool
  us = UnixStream.connect(sock_path) or return false
  _ = us.set_timeouts!(3000, 3000)
  _ = us.write_all!("hello-unix-ipc") or return false
  _ = us.shutdown!(NET_SHUTDOWN_WRITE)
  resp = us.read_all_str! or return false
  resp == "ack:hello-unix-ipc"
end

def test_unix_domain_sockets
  sock_path = "/tmp/demantoid_test_24_unix.sock"
  ul = UnixListener.bind(sock_path).unwrap

  cli_ok = task_scope do |s|
    t = s.spawn { unix_client_worker(sock_path) }
    conn = ul.accept.unwrap
    _ = conn.set_timeouts!(3000, 3000)
    req = conn.read_all_str!.unwrap
    assert req == "hello-unix-ipc"
    _ = conn.write_all!("ack:#{req}").unwrap
    _ = conn.shutdown!(NET_SHUTDOWN_WRITE)
    conn.close!
    t.join
  end
  assert cli_ok
  ul.close!
  _ = File.remove(sock_path)
  puts "  [OK] std.net real UnixListener/UnixStream IPC"
end

def test_dns
  assert dns_valid_label_len?(1) && dns_valid_label_len?(63)
  assert !dns_valid_label_len?(0) && !dns_valid_label_len?(64)
  assert dns_valid_name_len?(1) && dns_valid_name_len?(253) && !dns_valid_name_len?(254)
  assert dns_valid_header_len?(12) && !dns_valid_header_len?(11)

  ips = dns_lookup("localhost").unwrap
  assert !ips.empty?
  has_loopback = false
  i = 0
  while i < ips.size.to_int
    ip = ips[i].as_str
    if ip == "127.0.0.1" || ip == "::1"
      has_loopback = true
    end
    i += 1
  end
  assert has_loopback

  # RFC 1035 query wire roundtrip
  pkt = dns_build_query(0x1234_u16, "api.demantoid.dev", DNS_TYPE_A).unwrap
  hdr = dns_parse_header(pkt).unwrap
  assert hdr.id == 0x1234_u16
  assert !hdr.is_response?
  assert hdr.recursion_desired?
  assert hdr.qdcount == 1_u16 && hdr.ancount == 0_u16

  decoded_name, next_off = dns_decode_name(pkt, 12).unwrap
  assert decoded_name == "api.demantoid.dev"
  assert next_off + 4 == pkt.size.to_int
  puts "  [OK] std.dns real dns_lookup('localhost')=#{ips[0]} + RFC 1035 wire codec"
end

def test_tls
  assert tls_valid_content_type?(22) && !tls_valid_content_type?(19)
  assert tls_valid_record_version?(0x0303) && tls_valid_record_version?(0x0304)
  assert tls_valid_record_length?(16640) && !tls_valid_record_length?(16641)
  assert tls_record_total_size(100) == 105

  cfg = tls_config_default("api.demantoid.dev")
  cfg.with_alpn!("h2")
  assert cfg.valid?
  assert cfg.verify_peer

  enc = tls_encode_record_header(22_u8, 0x0303_u16, 512_u16).unwrap
  rh = tls_parse_record_header(enc, 0).unwrap
  assert rh.content_type == 22_u8
  assert rh.content_type_name == "Handshake"
  assert rh.version_name == "TLS 1.2"
  assert rh.length == 512_u16
  assert rh.total_size == 517

  sni_ext = tls_encode_sni_extension("api.demantoid.dev").unwrap
  assert sni_ext.size.to_int == 9 + 17

  tc = TlsClient.of(cfg, "api.demantoid.dev", 443)
  assert !tc.backend_available?
  assert tc.connect!.err?
  puts "  [OK] std.tls config + RFC 8446 record layer + SNI extension"
end

def test_http_pure_protocol
  # Multi-value headers & CRLF injection guard
  h = HttpHeaders.new
  assert h.append_checked!("Set-Cookie", "a=1; HttpOnly").ok?
  assert h.append_checked!("Set-Cookie", "b=2; Secure").ok?
  assert h.append_checked!("X-Bad", "ok\r\nInjected: evil").err?
  assert h.set_checked!("Bad Header", "val").err?
  cookies = h.get_all("set-cookie")
  assert cookies.size.to_int == 2
  assert cookies[0] == "a=1; HttpOnly" && cookies[1] == "b=2; Secure"

  # Chunked encode/decode roundtrip
  chunked = http_chunked_encode_sized("Hello Demantoid Chunked World!", 7)
  assert http_chunked_decode(chunked.as_str).unwrap == "Hello Demantoid Chunked World!"

  # Request smuggling guard: CL + TE simultaneously MUST fail!
  smuggled = "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 4\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"
  assert http_parse_request(smuggled).err?

  # Form encode/decode, multipart & auth
  fk = Array[String].new
  fv = Array[String].new
  fk.push!("name")
  fv.push!("ruby & rust")
  fk.push!("lang")
  fv.push!("demantoid")
  form = http_form_encode(fk, fv)
  assert form == "name=ruby+%26+rust&lang=demantoid"
  decoded_form = http_form_decode(form.as_str)
  assert decoded_form.size.to_int == 2
  k0, v0 = decoded_form[0]
  assert k0 == "name" && v0 == "ruby & rust"

  mp = http_multipart_build("BOUND42", fk, fv, "upload", "note.txt", "text/plain", "file-body")
  assert mp.contains?("--BOUND42\r\n") && mp.contains?("filename=\"note.txt\"") && mp.contains?("--BOUND42--\r\n")

  assert http_basic_auth("Aladdin", "open sesame") == "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
  assert http_bearer_auth("tok_xyz") == "Bearer tok_xyz"
  puts "  [OK] std.http headers, CRLF/smuggling guards, chunked, form, multipart, auth"
end

def http_client_e2e_worker(port: Int64) -> Bool
  base = "http://127.0.0.1:#{port}"

  # 1. GET /hello
  r1 = http_get("#{base}/hello") or return false
  return false if r1.status != 200 || r1.body != "Hello from Demantoid HTTP Server!"

  # 2. GET /users/:id (path param!)
  r2 = http_get("#{base}/users/42") or return false
  return false if r2.status != 200 || r2.body != "{\"id\":\"42\",\"ok\":true}"
  return false if r2.header("Content-Type") != "application/json"

  # 3. POST /echo with custom header + body
  ph = HttpHeaders.new
  ph.set!("X-Test-Header", "emerald-99")
  ph.set!("Content-Type", "text/plain")
  r3 = http_request("POST", "#{base}/echo", ph, "payload-from-client", 5000) or return false
  return false if r3.status != 200 || r3.body != "payload-from-client"
  return false if r3.header("X-Echo-Method") != "POST"
  return false if r3.header("X-Echo-Header") != "emerald-99"

  # 4. GET /chunked (Transfer-Encoding: chunked)
  r4 = http_get("#{base}/chunked") or return false
  return false if r4.status != 200 || r4.body != "Demantoid-Chunked-Stream-Verified!"

  # 5. GET /old -> 302 redirect -> GET /hello (2 requests on server!)
  r5 = http_get("#{base}/old") or return false
  return false if r5.status != 200 || r5.body != "Hello from Demantoid HTTP Server!"

  # 6. GET /static/a/b/c.txt (wildcard route!)
  r6 = http_get("#{base}/static/a/b/c.txt") or return false
  return false if r6.status != 200 || r6.body != "asset:a/b/c.txt"

  # 7. GET /missing -> 404
  r7 = http_get("#{base}/missing") or return false
  return false if r7.status != 404

  true
end

def test_http_e2e_server_and_client
  server = HttpServer.bind("127.0.0.1", 0).unwrap
  port = server.local_port.unwrap
  assert port > 0

  router = HttpRouter.new
  router.route_text!("GET", "/hello", 200, "Hello from Demantoid HTTP Server!")
  router.route_json!("GET", "/users/:id", 200, "{\"id\":\"{{id}}\",\"ok\":true}")
  router.route_echo!("POST", "/echo")
  router.route_chunked!("GET", "/chunked", "Demantoid-Chunked-Stream-Verified!")
  router.route_redirect!("GET", "/old", 302, "/hello")
  router.route_text!("GET", "/static/*filepath", 200, "asset:{{filepath}}")

  # Client makes 7 logical calls, /old redirects to /hello => 8 total HTTP requests served!
  ok = task_scope do |s|
    cli_task = s.spawn { http_client_e2e_worker(port) }
    served = server.serve_n!(router, 8).unwrap
    assert served == 8
    cli_task.join
  end
  assert ok
  server.close!
  puts "  [OK] std.http REAL localhost HttpServer + HttpClient E2E (8 reqs on 127.0.0.1:#{port})"
end

def test_websocket
  # RFC 6455 §1.3 official Sec-WebSocket-Accept test vector!
  assert ws_accept_key("dGhlIHNhbXBsZSBub25jZQ==") == "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
  hs_req = ws_handshake_request("example.com", "/chat", "dGhlIHNhbXBsZSBub25jZQ==")
  assert hs_req.contains?("Upgrade: websocket") && hs_req.contains?("Sec-WebSocket-Version: 13")
  hs_res = ws_handshake_response("dGhlIHNhbXBsZSBub25jZQ==")
  assert hs_res.contains?("101 Switching Protocols") && hs_res.contains?("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")

  assert ws_header_len(10, false) == 2
  assert ws_header_len(10, true) == 6
  assert ws_header_len(300, true) == 8
  assert ws_header_len(70000, false) == 10

  mk = ws_mask_key(0x37_u8, 0xFA_u8, 0x21_u8, 0x3D_u8)

  # Masked text frame roundtrip
  tf = ws_text_frame("Hello WebSocket RFC 6455!", true, mk)
  wire1 = ws_encode_frame(tf).unwrap
  dec1, off1 = ws_decode_frame(wire1, 0).unwrap
  assert off1 == wire1.size.to_int
  assert dec1.fin && dec1.opcode == WS_OP_TEXT && dec1.masked
  assert dec1.payload_str == "Hello WebSocket RFC 6455!"

  # 16-bit extended length payload (>125 bytes) masked roundtrip
  big_sb = StringBuf.with_capacity(200)
  i = 0
  while i < 200
    big_sb.push_byte!((65 + (i % 26)).to_u8)
    i += 1
  end
  big_str = big_sb.freeze
  tf_big = ws_text_frame(big_str.as_str, true, mk)
  wire_big = ws_encode_frame(tf_big).unwrap
  assert wire_big.size.to_int == 200 + 8
  dec_big, off_big = ws_decode_frame(wire_big, 0).unwrap
  assert off_big == wire_big.size.to_int && dec_big.payload_str == big_str

  # Close & Ping frames
  cf = ws_close_frame(WS_CLOSE_NORMAL, "bye", false, mk)
  wcf = ws_encode_frame(cf).unwrap
  dcf, _ = ws_decode_frame(wcf, 0).unwrap
  assert dcf.opcode == WS_OP_CLOSE && dcf.close_code == 1000

  pf = ws_ping_frame("hb", true, mk)
  wpf = ws_encode_frame(pf).unwrap
  dpf, _ = ws_decode_frame(wpf, 0).unwrap
  assert dpf.opcode == WS_OP_PING && dpf.payload_str == "hb"
  puts "  [OK] std.ws RFC 6455 handshake + masked/16-bit/control frame roundtrip"
end

def test_sse
  e1 = SseEvent.full("evt-1", "update", "line1\nline2", 2500)
  e2 = SseEvent.message("simple-ping")
  stream = ": heartbeat comment\n#{sse_format(e1)}#{sse_format(e2)}"

  parsed = sse_parse_stream(stream.as_str)
  assert parsed.size.to_int == 2
  assert parsed[0].id == "evt-1"
  assert parsed[0].event == "update"
  assert parsed[0].data == "line1\nline2"
  assert parsed[0].retry_ms == 2500

  assert parsed[1].event == "message"
  assert parsed[1].data == "simple-ping"
  puts "  [OK] std.sse format & stream parse roundtrip"
end

def test_url_and_html_upgrades
  # URL userinfo, port bounds, normalization, percent vs form decode
  u = "https://alice:s3cr3t@api.example.com:8443/v1/docs/c++/../guide.html?tag=a&tag=b#top"
  assert url_userinfo(u) == "alice:s3cr3t"
  assert url_username(u) == "alice"
  assert url_password(u) == "s3cr3t"
  assert url_host(u) == "api.example.com:8443"
  assert url_hostname(u) == "api.example.com"
  assert url_port(u) == 8443
  assert url_port("https://example.com:99999/") == -1
  assert url_effective_port("https://example.com/a") == 443
  assert url_normalize_path("/a/b/../c/./d") == "/a/c/d"
  assert url_normalize_path("/../../x") == "/x"

  assert url_percent_decode("c++%20guide") == "c++ guide"
  assert url_form_decode("c++%20guide") == "c   guide"
  tags = url_query_get_all("tag=rust&tag=ruby+lang", "tag")
  assert tags.size.to_int == 2 && tags[0] == "rust" && tags[1] == "ruby lang"

  # HTML Unicode numeric entities, strip_tags, sanitize XSS defense
  assert html_unescape("&#x00E9;&#8364;&copy;") == "é€©"
  assert html_strip_tags("<div>Hello <b>World</b>!<script>evil()</script> &amp; friends</div>") == "Hello World! & friends"

  dirty = "<p class=\"lead\" onclick=\"steal()\">Hi <script>alert(1)</script><a href=\"javascript:alert(2)\">bad</a> <a href=\"https://demantoid.dev\">good</a><img src=\"x\" onerror=\"boom()\"></p>"
  clean = html_sanitize(dirty)
  assert !clean.contains?("<script>")
  assert !clean.contains?("alert(")
  assert !clean.contains?("onclick")
  assert !clean.contains?("onerror")
  assert !clean.contains?("javascript:")
  assert clean.contains?("<p class=\"lead\">Hi ")
  assert clean.contains?("<a href=\"https://demantoid.dev\">good</a>")
  puts "  [OK] std.url & std.html upgrades (userinfo, normalize, Unicode entities, XSS sanitize)"
end

def main -> Int64
  puts "=== Program 24: Real Net, DNS, TLS, HTTP/1.1, WebSocket, SSE, URL & HTML Suite ==="
  test_net_ipv4_and_cidr
  test_udp_loopback
  test_unix_domain_sockets
  test_dns
  test_tls
  test_http_pure_protocol
  test_http_e2e_server_and_client
  test_websocket
  test_sse
  test_url_and_html_upgrades
  puts "ALL NET/HTTP/WS/SSE/DNS/TLS/URL/HTML TESTS PASSED!"
  0
end
