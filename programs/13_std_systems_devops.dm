# Program 13: Comprehensive Systems, CLI, Config, Encoding, Crypto, PRNG, UUID, Time, Log & Glob Suite
# Tests 14 hierarchical stdlib modules with official NIST/RFC test vectors and real assertions.

module StdSystemsDevopsTest

import std.prelude
import std.io
import std.io.fs
import std.io.path
import std.io.bytes
import std.data.envfile
import std.data.toml
import std.data.yaml
import std.crypto
import std.crypto.encoding
import std.crypto.rand
import std.crypto.uuid
import std.os
import std.os.time
import std.os.cli
import std.os.log
import std.text.glob

def main -> Int64
  puts "=== Demantoid Stdlib Systems & DevOps Verification Suite (14 modules) ==="

  # =========================================================================
  # 1. std.io & std.io.fs
  # =========================================================================
  tmp_path = "/tmp/dm_std_systems_test_io.txt"
  _ = fs.write_string(tmp_path, "line1\n") or return 1
  assert fs.exists?(tmp_path)
  st1 = fs.stat(tmp_path) or return 1
  assert st1.size == 6
  _ = fs.append_string(tmp_path, "line2\n") or return 1
  st2 = fs.stat(tmp_path) or return 1
  assert st2.size == 12
  assert fs.read_string(tmp_path).unwrap_or("") == "line1\nline2\n"

  f_read = File.open(tmp_path) or return 1
  br = BufReader[File].new(take f_read)
  lines = br.read_all_lines! or return 1
  assert lines.size == 2
  assert lines[0] == "line1"
  assert lines[1] == "line2"

  # Cursor + generic io.copy!
  src_cur = Cursor.from_str("alpha\nbeta\ngamma\n")
  dst_cur = Cursor.new
  copied = io.copy!(mut src_cur, mut dst_cur) or return 1
  assert copied == 17
  assert dst_cur.to_string == "alpha\nbeta\ngamma\n"

  _ = fs.remove_file(tmp_path) or return 1
  assert !fs.exists?(tmp_path)
  puts "  std.io + std.io.fs: PASS"

  # =========================================================================
  # 2. std.data.envfile
  # =========================================================================
  conf_doc = "# Config\nexport APP_MODE=\"staging\"\nexport WORKERS=8\nexport DEBUG=On\nEMPTY_KEY=\"\"\n\n[server]\nhost = \"127.0.0.1\" # local\nport = 9090\ntls = TRUE\nblank = \"\"\n\n[db]\nurl = 'postgres://localhost/app'\n"
  assert envfile.dotenv_get(conf_doc, "APP_MODE").unwrap_or("") == "staging"
  assert envfile.dotenv_get_i64(conf_doc, "WORKERS").unwrap_or(-1) == 8
  assert envfile.dotenv_get_bool?(conf_doc, "DEBUG")
  assert envfile.ini_has?(conf_doc, "", "EMPTY_KEY")
  assert envfile.ini_has?(conf_doc, "server", "blank")
  assert !envfile.ini_has?(conf_doc, "server", "nonexistent")
  assert envfile.ini_get_bool?(conf_doc, "server", "tls")
  assert envfile.ini_get(conf_doc, "server", "missing").none?

  secs = envfile.ini_sections(conf_doc)
  assert secs.size == 2
  assert secs[0] == "server"
  assert secs[1] == "db"

  skeys = envfile.ini_keys(conf_doc, "server")
  assert skeys.size == 4
  assert skeys[0] == "host"
  assert skeys[1] == "port"

  ib = IniBuilder.new
  ib.comment!("Generated")
  ib.section!("auth")
  ib.set!("provider", "oauth2")
  ib.set_i64!("timeout", 30)
  ib.set_bool!("strict", true)
  built_conf = ib.build!
  assert envfile.ini_get(built_conf, "auth", "provider").unwrap_or("") == "oauth2"
  assert envfile.ini_get_i64(built_conf, "auth", "timeout").unwrap_or(-1) == 30
  assert envfile.ini_get_bool?(built_conf, "auth", "strict")
  puts "  std.data.envfile:   PASS"

  # =========================================================================
  # 3. std.data.toml
  # =========================================================================
  toml_doc = "title = \"Demantoid\"\n\n[build]\nopt = 3\nratio = 0.75\nflags = [\"-O2\", \"say \\\"hi\\\", ok\", 'raw']\n\n[net.http]\nport = 8_080\n"
  assert toml.get_str(toml_doc, "", "title").unwrap_or("") == "Demantoid"
  assert toml.get_str(toml_doc, "", "missing").none?
  assert toml.get_f64(toml_doc, "build", "ratio").unwrap_or(0.0) == 0.75
  assert toml.get_f64(toml_doc, "build", "missing").none?
  assert toml.get_i64(toml_doc, "net.http", "port").unwrap_or(-1) == 8080

  t_arr = toml.get_array(toml_doc, "build", "flags")
  assert t_arr.size == 3
  assert t_arr[0] == "-O2"
  assert t_arr[1] == "say \"hi\", ok"
  assert t_arr[2] == "raw"

  t_tables = toml.tables(toml_doc)
  assert t_tables.size == 2
  assert t_tables[0] == "build"
  assert t_tables[1] == "net.http"

  t_keys = toml.keys(toml_doc, "build")
  assert t_keys.size == 3
  assert t_keys[0] == "opt"

  tb = TomlBuilder.new
  tb.comment!("TOML round-trip with escapes")
  tb.set_str!("msg", "hello \"world\"\npath\\to\\file")
  tb.table!("metrics")
  tb.set_f64!("threshold", 99.5)
  tb.set_i64!("retries", 5)
  tb.set_bool!("enabled", true)
  built_toml = tb.build!
  assert toml.get_str(built_toml, "", "msg").unwrap_or("") == "hello \"world\"\npath\\to\\file"
  assert toml.get_f64(built_toml, "metrics", "threshold").unwrap_or(0.0) == 99.5
  assert toml.get_bool(built_toml, "metrics", "enabled").unwrap_or(false)
  puts "  std.data.toml:      PASS"

  # =========================================================================
  # 4. std.data.yaml
  # =========================================================================
  yaml_doc = "app: demantoid\nquote_msg: \"line1\\n\\\"quoted\\\"\\tend\"\nserver:\n  host: 0.0.0.0\n  port: 4000\n  rate: 2.5\n  tls: YES\ntargets:\n  - x86_64\n  - arm64\n"
  assert yaml.get_str(yaml_doc, "", "app").unwrap_or("") == "demantoid"
  assert yaml.get_str(yaml_doc, "", "quote_msg").unwrap_or("") == "line1\n\"quoted\"\tend"
  assert yaml.get_str(yaml_doc, "server", "missing").none?
  assert yaml.get_i64(yaml_doc, "server", "port").unwrap_or(-1) == 4000
  assert yaml.get_f64(yaml_doc, "server", "rate").unwrap_or(0.0) == 2.5
  assert yaml.get_bool(yaml_doc, "server", "tls").unwrap_or(false)

  ylist = yaml.get_list(yaml_doc, "targets")
  assert ylist.size == 2
  assert ylist[1] == "arm64"

  yb = YamlBuilder.new
  yb.kv!("service", "api")
  yb.set_i64!("replicas", 4)
  yb.set_bool!("autoscale", true)
  built_yaml = yb.build!
  assert yaml.get_str(built_yaml, "", "service").unwrap_or("") == "api"
  assert yaml.get_i64(built_yaml, "", "replicas").unwrap_or(-1) == 4
  assert yaml.get_bool(built_yaml, "", "autoscale").unwrap_or(false)
  puts "  std.data.yaml:      PASS"

  # =========================================================================
  # 5. std.io.path
  # =========================================================================
  assert path.absolute?("/usr/local/bin")
  assert !path.absolute?("src/main.dm")
  assert path.relative?("src/main.dm")
  assert path.join("/usr/local/", "bin") == "/usr/local/bin"
  assert path.join("/", "etc") == "/etc"
  assert path.join("a/b", "/abs") == "/abs"
  assert path.join3("src", "std", "path.dm") == "src/std/path.dm"
  assert path.dirname("/a/b/c.dm") == "/a/b"
  assert path.dirname("/file.dm") == "/"
  assert path.dirname("file.dm") == "."
  assert path.dirname("/") == "/"
  assert path.basename("/a/b/c.dm") == "c.dm"
  assert path.basename("/a/b/") == "b"
  assert path.basename("/") == "/"
  assert path.extname("/a/b/archive.tar.gz") == ".gz"
  assert path.extname("/a/b/.gitignore") == ""
  assert path.stem("/a/b/main.dm") == "main"
  assert path.stem("/a/b/.env") == ".env"
  assert path.with_ext("/a/b/main.dm", "o") == "/a/b/main.o"
  assert path.with_ext("/a/b/main.dm", ".ll") == "/a/b/main.ll"
  assert path.with_ext("/a/b/main.dm", "") == "/a/b/main"
  assert path.has_ext?("/a/b/MAIN.DM", "dm")
  assert path.has_ext?("/a/b/MAIN.DM", ".dm")
  assert !path.has_ext?("/a/b/main.dm", "rs")
  assert path.normalize("/a/b/../c/./d//e") == "/a/c/d/e"
  assert path.normalize("/../../etc/hosts") == "/etc/hosts"
  assert path.normalize("a/b/../../..") == ".."
  assert path.normalize("./a/./b/..") == "a"
  assert path.normalize("") == "."
  puts "  std.io.path:        PASS"

  # =========================================================================
  # 6. std.crypto.encoding (Hex + RFC 4648 Base64 & Base64url vectors)
  # =========================================================================
  assert encoding.hex_nibble_to_ascii(0) == 48
  assert encoding.hex_nibble_to_ascii(10) == 97
  assert encoding.hex_nibble_to_ascii(15) == 102
  assert encoding.ascii_to_hex_nibble(48) == 0
  assert encoding.ascii_to_hex_nibble(70) == 15
  assert encoding.ascii_to_hex_nibble(102) == 15
  assert encoding.ascii_to_hex_nibble(122) == -1
  assert encoding.base64_encoded_len(0) == 0
  assert encoding.base64_encoded_len(1) == 4
  assert encoding.base64_encoded_len(3) == 4
  assert encoding.base64_encoded_len(4) == 8
  assert encoding.base64_decoded_max_len(8) == 6

  assert encoding.hex_encode_upper("Hello".bytes) == "48656C6C6F"
  assert encoding.hex_encode("Hello".bytes) == "48656c6c6f"
  hex_hello = encoding.hex_decode("48656c6C6f") or return 1
  assert bytes.to_string(hex_hello.as_bytes) == "Hello"
  assert encoding.hex_valid?("deadBEEF0123")
  assert !encoding.hex_valid?("abc")
  assert !encoding.hex_valid?("zzzz")

  # RFC 4648 Section 10 test vectors
  assert encoding.base64_encode("".bytes) == ""
  assert encoding.base64_encode("f".bytes) == "Zg=="
  assert encoding.base64_encode("fo".bytes) == "Zm8="
  assert encoding.base64_encode("foo".bytes) == "Zm9v"
  assert encoding.base64_encode("foob".bytes) == "Zm9vYg=="
  assert encoding.base64_encode("fooba".bytes) == "Zm9vYmE="
  assert encoding.base64_encode("foobar".bytes) == "Zm9vYmFy"

  b64_0 = encoding.base64_decode("") or return 1
  b64_1 = encoding.base64_decode("Zg==") or return 1
  b64_2 = encoding.base64_decode("Zm8=") or return 1
  b64_3 = encoding.base64_decode("Zm9v") or return 1
  b64_4 = encoding.base64_decode("Zm9vYg==") or return 1
  b64_5 = encoding.base64_decode("Zm9vYmE=") or return 1
  b64_6 = encoding.base64_decode("Zm9vYmFy") or return 1
  assert bytes.to_string(b64_0.as_bytes) == ""
  assert bytes.to_string(b64_1.as_bytes) == "f"
  assert bytes.to_string(b64_2.as_bytes) == "fo"
  assert bytes.to_string(b64_3.as_bytes) == "foo"
  assert bytes.to_string(b64_4.as_bytes) == "foob"
  assert bytes.to_string(b64_5.as_bytes) == "fooba"
  assert bytes.to_string(b64_6.as_bytes) == "foobar"

  # Base64url (no padding, '-' and '_' instead of '+' and '/')
  url_raw = encoding.hex_decode("fbfffe") or return 1
  assert encoding.base64_encode(url_raw.as_bytes) == "+//+"
  assert encoding.base64url_encode(url_raw.as_bytes) == "-__-"
  url_dec1 = encoding.base64url_decode("-__-") or return 1
  assert encoding.hex_encode(url_dec1.as_bytes) == "fbfffe"
  assert encoding.base64url_encode("fooba".bytes) == "Zm9vYmE"
  url_dec2 = encoding.base64url_decode("Zm9vYmE") or return 1
  assert bytes.to_string(url_dec2.as_bytes) == "fooba"
  puts "  std.crypto.encoding: PASS (RFC 4648 vectors verified)"

  # =========================================================================
  # 7. std.crypto (FNV-1a, DJB2, ct_eq?, NIST SHA-256 & RFC 4231 HMAC-SHA256)
  # =========================================================================
  assert crypto.sha256_padded_len(0_u64) == 64_u64
  assert crypto.sha256_padded_len(55_u64) == 64_u64
  assert crypto.sha256_padded_len(56_u64) == 128_u64
  assert crypto.sha256_padded_len(64_u64) == 128_u64

  assert crypto.fnv1a_64("".bytes) == 0xcbf29ce484222325_u64
  assert crypto.fnv1a_64("foobar".bytes) == 0x85944171f73967e8_u64
  assert crypto.fnv1a_32("foobar".bytes) == 0xbf9cf968_u32
  assert crypto.djb2_64("hello".bytes) == 210714636441_u64

  assert crypto.ct_eq?("secret-token".bytes, "secret-token".bytes)
  assert !crypto.ct_eq?("secret-token".bytes, "secret-tokeN".bytes)
  assert !crypto.ct_eq?("short".bytes, "longer".bytes)

  # NIST FIPS 180-4 SHA-256 test vectors
  assert crypto.sha256_hex("".bytes) == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
  assert crypto.sha256_hex("abc".bytes) == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
  assert crypto.sha256_hex("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq".bytes) == "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
  assert crypto.sha256_hex("The quick brown fox jumps over the lazy dog".bytes) == "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"

  # RFC 4231 HMAC-SHA256 Test Case 1 (20 bytes of 0x0b)
  key_tc1 = encoding.hex_decode("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b") or return 1
  assert crypto.hmac_sha256_hex(key_tc1.as_bytes, "Hi There".bytes) == "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"

  # RFC 4231 HMAC-SHA256 Test Case 2 (key = "Jefe")
  assert crypto.hmac_sha256_hex("Jefe".bytes, "what do ya want for nothing?".bytes) == "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"

  # RFC 4231 HMAC-SHA256 Test Case 6 (key > 64 bytes: 131 bytes of 0xaa)
  mut key_tc6 = String.with_capacity(131)
  ki = 0
  while ki < 131
    key_tc6.push_byte!(0xaa_u8)
    ki += 1
  end
  assert crypto.hmac_sha256_hex(key_tc6.bytes, "Test Using Larger Than Block-Size Key - Hash Key First".bytes) == "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
  puts "  std.crypto:         PASS (NIST SHA-256 + RFC 4231 HMAC-SHA256 verified)"

  # =========================================================================
  # 8. std.crypto.rand & std.crypto.uuid
  # =========================================================================
  assert rand.range_span(10, 20) == 11
  assert rand.map_index(17, 5) == 2

  rng1 = Rng.seeded(123456789_u64)
  rng2 = Rng.seeded(123456789_u64)
  assert rng1.next_u64! == rng2.next_u64!
  assert rng1.next_u64! == rng2.next_u64!

  ri = 0
  while ri < 50
    v = rng1.next_i64_range!(-5, 10)
    assert v >= -5 && v <= 10
    f = rng1.next_f64!
    assert f >= 0.0 && f < 1.0
    ri += 1
  end
  assert !rng1.coin_flip!(0.0)
  assert rng1.coin_flip!(1.0)
  _b = rng1.next_bool!

  rng_clk = Rng.from_clock
  _clk_val = rng_clk.next_u64!

  deck = Array[Int64].new
  di = 0
  while di < 20
    deck.push!(di)
    di += 1
  end
  rand.shuffle!(mut rng1, mut deck)
  dsum = 0
  di = 0
  while di < 20
    dsum += deck[di]
    di += 1
  end
  assert dsum == 190

  u1 = Uuid.v4
  u2 = Uuid.v4
  assert u1.version == 4
  assert u1.variant == 1
  assert u1.to_s.size == 36
  assert !u1.equals?(u2)
  u_parsed = Uuid.parse(u1.to_s) or return 1
  assert u_parsed.equals?(u1)
  u7 = Uuid.v7
  assert u7.version == 7
  puts "  std.crypto.rand+uuid: PASS (uuid_v4=#{u1.to_s})"

  # =========================================================================
  # 9. std.os.time
  # =========================================================================
  assert time.secs_to_ns(5) == 5000000000
  assert !time.is_leap_year?(1900)
  assert time.is_leap_year?(2000)
  assert time.is_leap_year?(2024)
  assert !time.is_leap_year?(2025)
  assert time.days_in_month(2024, 2) == 29
  assert time.days_in_month(2025, 2) == 28
  assert time.days_in_month(2025, 4) == 30
  assert time.days_in_month(2025, 12) == 31

  d1 = Duration.from_secs(90)
  d2 = Duration.from_ms(500)
  d3 = d1.add(d2)
  assert d3.as_ms == 90500
  assert d3.as_secs == 90
  assert d3.sub(d2).as_ms == 90000
  assert Duration.from_ms(450).humanize == "450ms"
  assert Duration.from_secs(12).humanize == "12s"
  assert Duration.from_secs(125).humanize == "2m 5s"
  assert Duration.from_hours(1).add(Duration.from_mins(2)).add(Duration.from_secs(3)).humanize == "1h 2m 3s"

  t0 = Instant.now
  spin = 0
  while spin < 1000
    spin += 1
  end
  el = t0.elapsed
  assert el.as_ns >= 0
  assert el.as_us >= 0
  assert el.as_ms >= 0

  assert time.now_ms > 0
  assert time.now_secs > 0
  assert time.monotonic_ns > 0

  # UTC Unix epoch <-> DateTime <-> ISO-8601 round-trips
  dt0 = DateTime.from_unix(0)
  assert dt0.to_iso8601 == "1970-01-01T00:00:00Z"
  assert dt0.to_unix == 0

  dt_leap = DateTime.from_unix(951782400)
  assert dt_leap.to_iso8601 == "2000-02-29T00:00:00Z"
  assert dt_leap.to_unix == 951782400

  dt_2023 = DateTime.from_unix(1700000000)
  assert dt_2023.to_iso8601 == "2023-11-14T22:13:20Z"
  assert dt_2023.to_unix == 1700000000

  dt_pre = DateTime.from_unix(-86400)
  assert dt_pre.to_iso8601 == "1969-12-31T00:00:00Z"
  assert dt_pre.to_unix == -86400

  dt_y2k38 = DateTime.from_unix(2147483647)
  assert dt_y2k38.to_iso8601 == "2038-01-19T03:14:07Z"
  assert dt_y2k38.to_unix == 2147483647
  puts "  std.os.time:        PASS (ISO-8601 & Instant verified)"

  # =========================================================================
  # 10. std.os & std.os.cli
  # =========================================================================
  assert os.env_has?("PATH")
  assert !os.env("PATH").unwrap_or("").empty?
  assert os.env_or("DM_UNSET_ENV_VAR_XYZ_999", "fallback_env") == "fallback_env"
  _raw = os.args

  sample_argv = Array[String].new
  sample_argv.push!("--verbose")
  sample_argv.push!("-dx")
  sample_argv.push!("--port")
  sample_argv.push!("8080")
  sample_argv.push!("--mode=turbo")
  sample_argv.push!("input.dm")
  sample_argv.push!("--")
  sample_argv.push!("--literal-arg")
  sample_argv.push!("output.o")

  parsed = cli.parse(sample_argv) or return 1
  assert parsed.has_flag?("verbose")
  assert parsed.has_flag?("--verbose")
  assert parsed.has_flag?("d")
  assert parsed.has_flag?("x")
  assert !parsed.has_flag?("quiet")
  assert parsed.get_opt("port").unwrap_or("") == "8080"
  assert parsed.get_opt_i64("port").unwrap_or(-1) == 8080
  assert parsed.get_opt_i64("missing").err?
  assert parsed.get_opt("mode").unwrap_or("") == "turbo"
  assert parsed.get_opt_or("host", "0.0.0.0") == "0.0.0.0"
  assert parsed.pos_count == 3
  assert parsed.pos(0).unwrap_or("") == "input.dm"
  assert parsed.pos(1).unwrap_or("") == "--literal-arg"
  assert parsed.pos(2).unwrap_or("") == "output.o"
  assert parsed.pos(99).none?
  puts "  std.os.cli:         PASS"

  # =========================================================================
  # 11. std.os.log
  # =========================================================================
  assert log.level_rank(LogLevel::Debug) == 0
  assert log.level_rank(LogLevel::Info) == 1
  assert log.level_rank(LogLevel::Warn) == 2
  assert log.level_rank(LogLevel::Error) == 3
  assert log.should_emit?(LogLevel::Warn, LogLevel::Info)
  assert !log.should_emit?(LogLevel::Debug, LogLevel::Info)

  tlog = Logger.new("server").with_timestamps(false)
  assert tlog.format_entry(LogLevel::Info, "started") == "[INFO] [server] started"
  flds = Array[LogField].new
  flds.push!(log.field("ms", "420"))
  assert tlog.format_fields(LogLevel::Warn, "slow query", flds) == "[WARN] [server] slow query ms=420"

  jlog = Logger.json("api", LogLevel::Warn).with_timestamps(false)
  assert jlog.format_entry(LogLevel::Error, "bad \"json\"") == "{\"level\":\"ERROR\",\"logger\":\"api\",\"msg\":\"bad \\\"json\\\"\"}"
  jflds = Array[LogField].new
  jflds.push!(log.field("path", "/v1"))
  assert jlog.format_fields(LogLevel::Info, "req", jflds) == "{\"level\":\"INFO\",\"logger\":\"api\",\"msg\":\"req\",\"path\":\"/v1\"}"

  # Timestamped entry via default Logger + Writer sink
  ts_cur = Cursor.new
  _ = log.write_entry!(mut ts_cur, Logger.new("server"), LogLevel::Info, "booted") or return 1
  assert ts_cur.to_string.contains?("[INFO] [server] booted")

  # Filtered emission (debug/info suppressed when min_level=Warn)
  wlog = Logger.with_level("devops", LogLevel::Warn)
  wlog.debug!("should not print")
  wlog.info!("should not print")
  puts "  std.os.log:         PASS"

  # =========================================================================
  # 12. std.text.glob
  # =========================================================================
  assert glob.match?("*.dm", "main.dm")
  assert !glob.match?("*.dm", "src/main.dm")
  assert glob.match?("src/*.dm", "src/main.dm")
  assert !glob.match?("src/*.dm", "src/sub/main.dm")
  assert glob.match?("src/**/*.dm", "src/main.dm")
  assert glob.match?("src/**/*.dm", "src/a/b/main.dm")
  assert glob.match?("**/*.dm", "main.dm")
  assert glob.match?("**/*.dm", "std/crypto.dm")
  assert glob.match?("file?.txt", "file1.txt")
  assert !glob.match?("file?.txt", "file12.txt")
  assert glob.match?("test_[a-z][0-9].dm", "test_k7.dm")
  assert !glob.match?("test_[a-z][0-9].dm", "test_A7.dm")
  assert glob.match?("log_[!0-9].txt", "log_a.txt")
  assert !glob.match?("log_[!0-9].txt", "log_5.txt")

  # ReDoS resistance check: must complete immediately (O(P*T), 0 backtracking)
  assert !glob.match?("*a*a*a*a*a*a*a*b", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")

  paths = Array[String].new
  paths.push!("std/io.dm")
  paths.push!("std/crypto.dm")
  paths.push!("docs/stdlib_design.md")
  paths.push!("programs/13_std_systems_devops.dm")
  filtered = glob.filter("**/*.dm", paths)
  assert filtered.size == 3
  assert filtered[0] == "std/io.dm"
  assert filtered[1] == "std/crypto.dm"
  assert filtered[2] == "programs/13_std_systems_devops.dm"
  puts "  std.text.glob:      PASS (ReDoS-free iterative DP verified)"

  puts "ALL SYSTEMS & DEVOPS MODULES PASSED!"
  0
end
