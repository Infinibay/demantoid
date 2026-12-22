# Programa 13: Comprehensive Systems, CLI, Config, Encoding, Crypto, PRNG, Time, Log, SemVer & Glob Suite
# Tests ALL 13 `std-systems` modules with official NIST/RFC test vectors and real assertions.

module StdSystemsDevopsTest

import std.io
import std.conf
import std.toml
import std.yaml
import std.path
import std.encoding
import std.crypto
import std.rand
import std.time
import std.cli
import std.log
import std.semver
import std.glob

def main -> Int64
  puts "=== Demantoid Stdlib Systems & DevOps Verification Suite (13 modules) ==="

  # =========================================================================
  # 1. std.io
  # =========================================================================
  print_divider(0)
  print_divider(-10)
  print_divider(40)
  print_divider(72)

  tmp_path = "/tmp/dm_std_systems_test_io.txt"
  assert write_text(tmp_path, "line1\n")
  assert file_exists?(tmp_path)
  assert file_size(tmp_path) == 6
  assert append_text(tmp_path, "line2\n")
  assert file_size(tmp_path) == 12
  assert read_text(tmp_path) == "line1\nline2\n"

  lines = read_lines(tmp_path)
  assert lines.size == 2
  assert lines[0] == "line1"
  assert lines[1] == "line2"

  out_lines = Array[String].new
  out_lines.push!("alpha")
  out_lines.push!("beta")
  out_lines.push!("gamma")
  assert write_lines(tmp_path, out_lines)
  read_back = read_lines(tmp_path)
  assert read_back.size == 3
  assert read_back[0] == "alpha"
  assert read_back[1] == "beta"
  assert read_back[2] == "gamma"

  assert remove_file(tmp_path)
  assert !file_exists?(tmp_path)
  assert file_size(tmp_path) == -1
  print_kv("std.io", "PASS")

  # =========================================================================
  # 2. std.conf
  # =========================================================================
  conf_doc = "# Config\nexport APP_MODE=\"staging\"\nexport WORKERS=8\nexport DEBUG=On\nEMPTY_KEY=\"\"\n\n[server]\nhost = \"127.0.0.1\" # local\nport = 9090\ntls = TRUE\nblank = \"\"\n\n[db]\nurl = 'postgres://localhost/app'\n"
  assert env_get(conf_doc, "APP_MODE") == "staging"
  assert env_get_i64(conf_doc, "WORKERS", 1) == 8
  assert env_get_bool?(conf_doc, "DEBUG")
  assert conf_has?(conf_doc, "", "EMPTY_KEY")
  assert conf_has?(conf_doc, "server", "blank")
  assert !conf_has?(conf_doc, "server", "nonexistent")
  assert conf_get_bool?(conf_doc, "server", "tls")
  assert conf_get_or(conf_doc, "server", "missing", "fallback") == "fallback"

  secs = conf_sections(conf_doc)
  assert secs.size == 2
  assert secs[0] == "server"
  assert secs[1] == "db"

  skeys = conf_keys(conf_doc, "server")
  assert skeys.size == 4
  assert skeys[0] == "host"
  assert skeys[1] == "port"

  rkeys = conf_keys(conf_doc, "")
  assert rkeys.size == 4
  assert rkeys[0] == "APP_MODE"

  cb = ConfBuilder.new
  cb.comment!("Generated")
  cb.section!("auth")
  cb.set!("provider", "oauth2")
  cb.set_i64!("timeout", 30)
  cb.set_bool!("strict", true)
  built_conf = cb.build!
  assert conf_get(built_conf, "auth", "provider") == "oauth2"
  assert conf_get_i64(built_conf, "auth", "timeout", 0) == 30
  assert conf_get_bool?(built_conf, "auth", "strict")
  print_kv("std.conf", "PASS")

  # =========================================================================
  # 3. std.toml
  # =========================================================================
  toml_doc = "title = \"Demantoid\"\n\n[build]\nopt = 3\nratio = 0.75\nflags = [\"-O2\", \"say \\\"hi\\\", ok\", 'raw']\n\n[net.http]\nport = 8_080\n"
  assert toml_get_str_or(toml_doc, "", "title", "none") == "Demantoid"
  assert toml_get_str_or(toml_doc, "", "missing", "fallback") == "fallback"
  assert toml_get_f64(toml_doc, "build", "ratio", 0.0) == 0.75
  assert toml_get_f64(toml_doc, "build", "missing", 1.5) == 1.5
  assert toml_get_i64(toml_doc, "net.http", "port", 0) == 8080

  t_arr = toml_get_array(toml_doc, "build", "flags")
  assert t_arr.size == 3
  assert t_arr[0] == "-O2"
  assert t_arr[1] == "say \"hi\", ok"
  assert t_arr[2] == "raw"

  t_tables = toml_tables(toml_doc)
  assert t_tables.size == 2
  assert t_tables[0] == "build"
  assert t_tables[1] == "net.http"

  t_keys = toml_keys(toml_doc, "build")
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
  assert toml_get_str(built_toml, "", "msg") == "hello \"world\"\npath\\to\\file"
  assert toml_get_f64(built_toml, "metrics", "threshold", 0.0) == 99.5
  assert toml_get_bool?(built_toml, "metrics", "enabled")
  print_kv("std.toml", "PASS")

  # =========================================================================
  # 4. std.yaml
  # =========================================================================
  yaml_doc = "app: demantoid\nquote_msg: \"line1\\n\\\"quoted\\\"\\tend\"\nserver:\n  host: 0.0.0.0\n  port: 4000\n  rate: 2.5\n  tls: YES\n  tags: [alpha, \"beta, two\", 'gamma']\ntargets:\n  - x86_64\n  - arm64\n"
  assert yaml_get(yaml_doc, "", "app") == "demantoid"
  assert yaml_get(yaml_doc, "", "quote_msg") == "line1\n\"quoted\"\tend"
  assert yaml_get_or(yaml_doc, "server", "missing", "def") == "def"
  assert yaml_get_i64(yaml_doc, "server", "port", 0) == 4000
  assert yaml_get_f64(yaml_doc, "server", "rate", 0.0) == 2.5
  assert yaml_get_bool?(yaml_doc, "server", "tls")

  yflow = yaml_get_flow_list(yaml_doc, "server", "tags")
  assert yflow.size == 3
  assert yflow[0] == "alpha"
  assert yflow[1] == "beta, two"
  assert yflow[2] == "gamma"

  ylist = yaml_get_list(yaml_doc, "targets")
  assert ylist.size == 2
  assert ylist[1] == "arm64"

  yb = YamlBuilder.new
  yb.kv!("service", "api")
  yb.set_i64!("replicas", 4)
  yb.set_bool!("autoscale", true)
  built_yaml = yb.build!
  assert yaml_get(built_yaml, "", "service") == "api"
  assert yaml_get_i64(built_yaml, "", "replicas", 0) == 4
  assert yaml_get_bool?(built_yaml, "", "autoscale")
  print_kv("std.yaml", "PASS")

  # =========================================================================
  # 5. std.path
  # =========================================================================
  assert path_absolute?("/usr/local/bin")
  assert !path_absolute?("src/main.dm")
  assert path_relative?("src/main.dm")
  assert path_join("/usr/local/", "bin") == "/usr/local/bin"
  assert path_join("/", "etc") == "/etc"
  assert path_join("a/b", "/abs") == "/abs"
  assert path_join3("src", "std", "path.dm") == "src/std/path.dm"
  assert path_dirname("/a/b/c.dm") == "/a/b"
  assert path_dirname("/file.dm") == "/"
  assert path_dirname("file.dm") == "."
  assert path_dirname("/") == "/"
  assert path_basename("/a/b/c.dm") == "c.dm"
  assert path_basename("/a/b/") == "b"
  assert path_basename("/") == "/"
  assert path_extname("/a/b/archive.tar.gz") == ".gz"
  assert path_extname("/a/b/.gitignore") == ""
  assert path_stem("/a/b/main.dm") == "main"
  assert path_stem("/a/b/.env") == ".env"
  assert path_with_ext("/a/b/main.dm", "o") == "/a/b/main.o"
  assert path_with_ext("/a/b/main.dm", ".ll") == "/a/b/main.ll"
  assert path_with_ext("/a/b/main.dm", "") == "/a/b/main"
  assert path_has_ext?("/a/b/MAIN.DM", "dm")
  assert path_has_ext?("/a/b/MAIN.DM", ".dm")
  assert !path_has_ext?("/a/b/main.dm", "rs")
  assert path_normalize("/a/b/../c/./d//e") == "/a/c/d/e"
  assert path_normalize("/../../etc/hosts") == "/etc/hosts"
  assert path_normalize("a/b/../../..") == ".."
  assert path_normalize("./a/./b/..") == "a"
  assert path_normalize("") == "."
  print_kv("std.path", "PASS")

  # =========================================================================
  # 6. std.encoding (Hex + RFC 4648 Base64 & Base64url vectors)
  # =========================================================================
  assert hex_nibble_to_ascii(0) == 48
  assert hex_nibble_to_ascii(10) == 65
  assert hex_nibble_to_ascii(15) == 70
  assert ascii_to_hex_nibble(48) == 0
  assert ascii_to_hex_nibble(70) == 15
  assert ascii_to_hex_nibble(102) == 15
  assert ascii_to_hex_nibble(122) == -1
  assert base64_encoded_len(0) == 0
  assert base64_encoded_len(1) == 4
  assert base64_encoded_len(3) == 4
  assert base64_encoded_len(4) == 8
  assert base64_decoded_max_len(8) == 6

  assert hex_encode("Hello".bytes) == "48656C6C6F"
  assert hex_encode_lower("Hello".bytes) == "48656c6c6f"
  assert hex_decode("48656c6C6f") == "Hello"
  assert hex_valid?("deadBEEF0123")
  assert !hex_valid?("abc")
  assert !hex_valid?("zzzz")

  # RFC 4648 Section 10 test vectors
  assert base64_encode("".bytes) == ""
  assert base64_encode("f".bytes) == "Zg=="
  assert base64_encode("fo".bytes) == "Zm8="
  assert base64_encode("foo".bytes) == "Zm9v"
  assert base64_encode("foob".bytes) == "Zm9vYg=="
  assert base64_encode("fooba".bytes) == "Zm9vYmE="
  assert base64_encode("foobar".bytes) == "Zm9vYmFy"

  assert base64_decode("") == ""
  assert base64_decode("Zg==") == "f"
  assert base64_decode("Zm8=") == "fo"
  assert base64_decode("Zm9v") == "foo"
  assert base64_decode("Zm9vYg==") == "foob"
  assert base64_decode("Zm9vYmE=") == "fooba"
  assert base64_decode("Zm9vYmFy") == "foobar"

  # Base64url (no padding, '-' and '_' instead of '+' and '/')
  url_raw = hex_decode("fbfffe")
  assert base64_encode(url_raw.bytes) == "+//+"
  assert base64url_encode(url_raw.bytes) == "-__-"
  assert hex_encode_lower(base64url_decode("-__-").bytes) == "fbfffe"
  assert base64url_encode("fooba".bytes) == "Zm9vYmE"
  assert base64url_decode("Zm9vYmE") == "fooba"
  print_kv("std.encoding", "PASS (RFC 4648 vectors verified)")

  # =========================================================================
  # 7. std.crypto (FNV-1a, DJB2, ct_eq?, NIST SHA-256 & RFC 4231 HMAC-SHA256)
  # =========================================================================
  assert crypto_sha256_padded_len(0_u64) == 64_u64
  assert crypto_sha256_padded_len(55_u64) == 64_u64
  assert crypto_sha256_padded_len(56_u64) == 128_u64
  assert crypto_sha256_padded_len(64_u64) == 128_u64

  assert fnv1a_64("".bytes) == 0xcbf29ce484222325_u64
  assert fnv1a_64("foobar".bytes) == 0x85944171f73967e8_u64
  assert fnv1a_32("foobar".bytes) == 0xbf9cf968_u32
  assert djb2_64("hello".bytes) == 210714636441_u64

  assert ct_eq?("secret-token".bytes, "secret-token".bytes)
  assert !ct_eq?("secret-token".bytes, "secret-tokeN".bytes)
  assert !ct_eq?("short".bytes, "longer".bytes)

  # NIST FIPS 180-4 SHA-256 test vectors
  assert sha256_hex("".bytes) == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
  assert sha256_hex("abc".bytes) == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
  assert sha256_hex("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq".bytes) == "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
  assert sha256_hex("The quick brown fox jumps over the lazy dog".bytes) == "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"

  # RFC 4231 HMAC-SHA256 Test Case 1 (20 bytes of 0x0b)
  key_tc1 = hex_decode("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b")
  assert hmac_sha256_hex(key_tc1.bytes, "Hi There".bytes) == "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"

  # RFC 4231 HMAC-SHA256 Test Case 2 (key = "Jefe")
  assert hmac_sha256_hex("Jefe".bytes, "what do ya want for nothing?".bytes) == "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"

  # RFC 4231 HMAC-SHA256 Test Case 6 (key > 64 bytes: 131 bytes of 0xaa)
  kbuf = StringBuf.with_capacity(131)
  ki = 0
  while ki < 131
    kbuf.push_byte!(0xaa_u8)
    ki += 1
  end
  key_tc6 = kbuf.freeze
  assert hmac_sha256_hex(key_tc6.bytes, "Test Using Larger Than Block-Size Key - Hash Key First".bytes) == "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
  print_kv("std.crypto", "PASS (NIST SHA-256 + RFC 4231 HMAC-SHA256 verified)")

  # =========================================================================
  # 8. std.rand
  # =========================================================================
  assert rand_range_span(10, 20) == 11
  assert rand_map_index(17, 5) == 2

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
  rand_shuffle_i64!(mut rng1, mut deck)
  dsum = 0
  di = 0
  while di < 20
    dsum += deck[di]
    di += 1
  end
  assert dsum == 190

  u1 = uuid_v4!(mut rng1)
  u2 = uuid_v4!(mut rng1)
  assert u1.size == 36
  assert u2.size == 36
  assert u1 != u2
  assert u1.byte_at(8) == 45_u8
  assert u1.byte_at(13) == 45_u8
  assert u1.byte_at(14) == 52_u8 # '4'
  assert u1.byte_at(18) == 45_u8
  vchar = u1.byte_at(19)
  assert vchar == 56_u8 || vchar == 57_u8 || vchar == 97_u8 || vchar == 98_u8 # '8','9','a','b'
  assert u1.byte_at(23) == 45_u8
  print_kv("std.rand", "PASS (uuid_v4=#{u1})")

  # =========================================================================
  # 9. std.time
  # =========================================================================
  assert time_secs_to_ms(5) == 5000
  assert time_mins_to_secs(3) == 180
  assert time_hours_to_secs(2) == 7200
  assert time_ms_to_ns(4) == 4000000
  assert !time_is_leap_year?(1900)
  assert time_is_leap_year?(2000)
  assert time_is_leap_year?(2024)
  assert !time_is_leap_year?(2025)
  assert time_days_in_month(2024, 2) == 29
  assert time_days_in_month(2025, 2) == 28
  assert time_days_in_month(2025, 4) == 30
  assert time_days_in_month(2025, 12) == 31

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

  sw = Stopwatch.start
  spin = 0
  while spin < 1000
    spin += 1
  end
  assert sw.elapsed_ns >= 0
  assert sw.elapsed_us >= 0
  assert sw.elapsed_ms >= 0
  sw.reset!
  assert sw.elapsed_ns >= 0

  assert time_now_ms > 0
  assert time_now_secs > 0
  assert time_monotonic_ns > 0

  # UTC Unix epoch <-> DateTime <-> ISO-8601 round-trips
  dt0 = utc_from_unix(0)
  assert utc_format_iso8601(dt0) == "1970-01-01T00:00:00Z"
  assert utc_to_unix(dt0) == 0

  dt_leap = utc_from_unix(951782400)
  assert utc_format_iso8601(dt_leap) == "2000-02-29T00:00:00Z"
  assert utc_to_unix(dt_leap) == 951782400

  dt_2023 = utc_from_unix(1700000000)
  assert utc_format_iso8601(dt_2023) == "2023-11-14T22:13:20Z"
  assert utc_to_unix(dt_2023) == 1700000000

  dt_pre = utc_from_unix(-86400)
  assert utc_format_iso8601(dt_pre) == "1969-12-31T00:00:00Z"
  assert utc_to_unix(dt_pre) == -86400

  dt_y2k38 = utc_from_unix(2147483647)
  assert utc_format_iso8601(dt_y2k38) == "2038-01-19T03:14:07Z"
  assert utc_to_unix(dt_y2k38) == 2147483647
  print_kv("std.time", "PASS (ISO-8601 & Stopwatch verified)")

  # =========================================================================
  # 10. std.cli
  # =========================================================================
  assert cli_env_has?("PATH")
  assert !cli_env_get("PATH").empty?
  assert cli_env_get_or("DM_UNSET_ENV_VAR_XYZ_999", "fallback_env") == "fallback_env"
  _raw = cli_raw_args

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

  parsed = cli_parse(sample_argv)
  assert parsed.has_flag?("verbose")
  assert parsed.has_flag?("--verbose")
  assert parsed.has_flag?("d")
  assert parsed.has_flag?("x")
  assert !parsed.has_flag?("quiet")
  assert parsed.get_opt("port") == "8080"
  assert parsed.get_opt_i64("port", 80) == 8080
  assert parsed.get_opt_i64("missing", 443) == 443
  assert parsed.get_opt("mode") == "turbo"
  assert parsed.get_opt_or("host", "0.0.0.0") == "0.0.0.0"
  assert parsed.positional_count == 3
  assert parsed.positional(0) == "input.dm"
  assert parsed.positional(1) == "--literal-arg"
  assert parsed.positional(2) == "output.o"
  assert parsed.positional(99) == ""
  print_kv("std.cli", "PASS")

  # =========================================================================
  # 11. std.log
  # =========================================================================
  assert log_level_code(LogLevel::Debug) == 0
  assert log_level_code(LogLevel::Info) == 1
  assert log_level_code(LogLevel::Warn) == 2
  assert log_level_code(LogLevel::Error) == 3
  assert log_should_emit?(2, 1)
  assert !log_should_emit?(0, 1)

  tlog = Logger.new("server")
  assert tlog.format_line(1, "started") == "[INFO] [server] started"
  assert tlog.format_kv(2, "slow query", "ms", "420") == "[WARN] [server] slow query ms=420"

  jlog = Logger.json("api", 2)
  assert jlog.format_line(3, "bad \"json\"") == "{\"level\":\"ERROR\",\"logger\":\"api\",\"msg\":\"bad \\\"json\\\"\"}"
  assert jlog.format_kv(1, "req", "path", "/v1") == "{\"level\":\"INFO\",\"logger\":\"api\",\"msg\":\"req\",\"path\":\"/v1\"}"

  # Filtered emission (debug suppressed when min_level=2)
  wlog = Logger.with_level("devops", 2)
  wlog.debug!("should not print")
  wlog.info!("should not print")
  print_kv("std.log", "PASS")

  # =========================================================================
  # 12. std.semver
  # =========================================================================
  assert semver_compare_triples(1, 2, 3, 1, 2, 3) == 0
  assert semver_compare_triples(1, 2, 3, 1, 2, 4) == -1
  assert semver_compare_triples(2, 0, 0, 1, 9, 9) == 1
  assert semver_caret_compatible?(1, 5, 0, 1, 2, 3)
  assert !semver_caret_compatible?(2, 0, 0, 1, 2, 3)

  v1 = semver_parse("v1.4.2-rc.1+build.9")
  assert v1.valid
  assert v1.major == 1 && v1.minor == 4 && v1.patch == 2
  assert semver_format(v1) == "1.4.2"

  v_bad = semver_parse("1.2")
  assert !v_bad.valid
  assert !semver_parse("1.x.3").valid

  assert semver_satisfies?(v1, "^1.2.0")
  assert !semver_satisfies?(v1, "^2.0.0")
  assert semver_satisfies?(v1, "~1.4.0")
  assert !semver_satisfies?(v1, "~1.3.0")
  assert semver_satisfies?(v1, ">=1.0.0, <2.0.0")
  assert !semver_satisfies?(v1, ">=1.5.0")
  assert semver_satisfies?(v1, "=1.4.2")

  v0 = semver_parse("0.2.5")
  assert semver_satisfies?(v0, "^0.2.3")
  assert !semver_satisfies?(v0, "^0.3.0")
  v00 = semver_parse("0.0.3")
  assert semver_satisfies?(v00, "^0.0.3")
  assert !semver_satisfies?(semver_parse("0.0.4"), "^0.0.3")
  print_kv("std.semver", "PASS")

  # =========================================================================
  # 13. std.glob
  # =========================================================================
  assert glob_match?("*.dm", "main.dm")
  assert !glob_match?("*.dm", "src/main.dm")
  assert glob_match?("src/*.dm", "src/main.dm")
  assert !glob_match?("src/*.dm", "src/sub/main.dm")
  assert glob_match?("src/**/*.dm", "src/main.dm")
  assert glob_match?("src/**/*.dm", "src/a/b/main.dm")
  assert glob_match?("**/*.dm", "main.dm")
  assert glob_match?("**/*.dm", "std/crypto.dm")
  assert glob_match?("file?.txt", "file1.txt")
  assert !glob_match?("file?.txt", "file12.txt")
  assert glob_match?("test_[a-z][0-9].dm", "test_k7.dm")
  assert !glob_match?("test_[a-z][0-9].dm", "test_A7.dm")
  assert glob_match?("log_[!0-9].txt", "log_a.txt")
  assert !glob_match?("log_[!0-9].txt", "log_5.txt")

  # ReDoS resistance check: must complete immediately (O(P*T), 0 backtracking)
  assert !glob_match?("*a*a*a*a*a*a*a*b", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")

  paths = Array[String].new
  paths.push!("std/io.dm")
  paths.push!("std/crypto.dm")
  paths.push!("docs/stdlib_design.md")
  paths.push!("programs/13_std_systems_devops.dm")
  filtered = glob_filter("**/*.dm", paths)
  assert filtered.size == 3
  assert filtered[0] == "std/io.dm"
  assert filtered[1] == "std/crypto.dm"
  assert filtered[2] == "programs/13_std_systems_devops.dm"
  print_kv("std.glob", "PASS (ReDoS-free iterative DP verified)")

  puts "ALL 13 STD-SYSTEMS MODULES PASSED!"
  0
end
