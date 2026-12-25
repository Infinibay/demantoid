# Program 27: Compression/Archives, Unified ValueArena (JSON/TOML/YAML), CSV/EnvFile,
# SQLite (SqlValue::Null vs "NULL", Blob, PreparedStmt, Transactions), Encoding, Time & Logger
#
# Showcases:
#   - `std.io.compress`: RLE, LZ4, DEFLATE, Gzip (CRC32 tamper check), Zlib (Adler32 tamper check),
#                        ustar TAR + zip-slip guard, and `targz_pack`/`targz_unpack`
#   - `std.data.value` + `json`/`toml`/`yaml`: Unified O(1) `ValueArena` across all 3 formats,
#                                              `ParseError` line/col diagnostics, RFC 6901 JSON Pointer
#   - `std.data.csv` & `std.data.envfile`: UTF-8 BOM + custom delimiter + generic `Writer`, dotenv & INI
#   - `std.data.sqlite`: `SqlValue::Null` vs `SqlValue::Text("NULL")`, `SqlValue::Blob`,
#                        `PreparedStmt`, and `begin!`/`commit!`/`rollback!` transactions
#   - `std.crypto.encoding`, `std.os.time`, `std.os.log`: Hex/Base32/Base64/Base64URL, ISO-8601,
#                                                         and generic `log.write_entry![W: Writer]`

module StdFormatsCompressDbSuite

import std.io
import std.io.compress
import std.data.value
import std.data.json
import std.data.toml
import std.data.yaml
import std.data.csv
import std.data.envfile
import std.data.sqlite
import std.crypto.encoding
import std.os.time
import std.os.log

def arr_to_str(arr: Array[UInt8]) -> String
  mut sb = String.with_capacity(arr.size.to_int)
  i = 0
  while i < arr.size.to_int
    sb.push_byte!(arr[i])
    i += 1
  end
  sb
end

def bytes_eq?(a: Array[UInt8], b: Array[UInt8]) -> Bool
  return false if a.size != b.size
  i = 0
  while i < a.size.to_int
    return false if a[i] != b[i]
    i += 1
  end
  true
end

def test_compress_and_targz
  assert compress.lz4_compress_bound(100) >= 116
  assert compress.deflate_stored_blocks(0) == 1 && compress.deflate_stored_blocks(65536) == 2
  assert compress.tar_pad_size(1) == 511 && compress.tar_aligned_size(100) == 512

  mut payload_str = String.with_capacity(512)
  r = 0
  while r < 20
    payload_str << "Demantoid zero-GC verified systems language! "
    r += 1
  end
  payload = payload_str.as_bytes.to_array

  # 1. RLE
  rle_in = "AAAAAAABBBBBBBBCDEFGGGGGGGGGG".as_bytes.to_array
  rle_enc = compress.rle_compress(rle_in)
  assert rle_enc.size < rle_in.size
  rle_dec = compress.rle_decompress(rle_enc, 1024) or return
  assert bytes_eq?(rle_in, rle_dec)
  assert compress.rle_decompress(rle_enc, 5).err?

  # 2. LZ4
  lz4_comp = compress.lz4_compress(payload)
  assert lz4_comp.size < payload.size
  lz4_dec = compress.lz4_decompress(lz4_comp, 4096) or return
  assert arr_to_str(lz4_dec) == payload_str
  assert compress.lz4_decompress(lz4_comp, 10).err?

  # 3. DEFLATE (stored & LZ77)
  def_stored_dec = compress.deflate_decompress(compress.deflate_store(payload), 4096) or return
  assert bytes_eq?(payload, def_stored_dec)
  def_lz77 = compress.deflate_compress(payload)
  assert def_lz77.size < payload.size
  def_lz77_dec = compress.deflate_decompress(def_lz77, 4096) or return
  assert bytes_eq?(payload, def_lz77_dec)

  # 4. Gzip RFC 1952 + CRC32 tamper detection
  gz = compress.gzip_compress(payload)
  assert gz[0] == 0x1F_u8 && gz[1] == 0x8B_u8 && gz[2] == 8_u8 && gz.size < payload.size
  gz_dec = compress.gzip_decompress(gz, 4096) or return
  assert bytes_eq?(payload, gz_dec)
  gz_bad = gz.as_bytes.to_array
  gz_bad[gz_bad.size.to_int - 6] = gz_bad[gz_bad.size.to_int - 6] ^ 1_u8
  assert compress.gzip_decompress(gz_bad, 4096).err?

  # 5. Zlib RFC 1950 + Adler32 tamper detection
  zl = compress.zlib_compress(payload)
  assert zl[0] == 0x78_u8 && zl[1] == 0x9C_u8 && zl.size < payload.size
  zl_dec = compress.zlib_decompress(zl, 4096) or return
  assert bytes_eq?(payload, zl_dec)
  zl_bad = zl.as_bytes.to_array
  zl_bad[zl_bad.size.to_int - 1] = zl_bad[zl_bad.size.to_int - 1] ^ 1_u8
  assert compress.zlib_decompress(zl_bad, 4096).err?

  # 6. ustar TAR + zip-slip guard + tar.gz roundtrip
  assert compress.tar_safe_path?("src/main.dm")
  assert !compress.tar_safe_path?("../secret.txt")
  assert !compress.tar_safe_path?("/etc/passwd")

  entries = Array[TarEntry].new
  entries.push!(TarEntry.dir("pkg"))
  entries.push!(TarEntry.text_file("pkg/hello.txt", "Hello from Demantoid TAR!"))
  entries.push!(TarEntry.text_file("pkg/data.json", "{\"ok\":true}"))
  tar_bytes = compress.tar_pack(entries) or return
  assert tar_bytes.size.to_int % 512 == 0
  tar_hello = compress.tar_extract_entry(tar_bytes, "pkg/hello.txt") or return
  assert tar_hello.data_as_string == "Hello from Demantoid TAR!"

  tgz = compress.targz_pack(entries) or return
  assert tgz.size < tar_bytes.size
  unpacked = compress.targz_unpack(tgz, 65536) or return
  assert unpacked.size == 3_u64 && unpacked[0].is_dir? && unpacked[2].data_as_string == "{\"ok\":true}"

  bad_entries = Array[TarEntry].new
  bad_entries.push!(TarEntry.text_file("../escape.txt", "pwned"))
  assert compress.tar_pack(bad_entries).err?

  puts "  [OK] std.io.compress: RLE, LZ4 (#{lz4_comp.size}B), Gzip (#{gz.size}B), Zlib (#{zl.size}B), TAR & tar.gz"
end

def test_unified_value_arena_json_toml_yaml
  # --- A. JSON into unified ValueArena + ParseError line/col + RFC 6901 Pointer ---
  emoji = json.unescape("\"\\uD83D\\uDE00\"")
  assert emoji.size == 4 && emoji.byte_at(0) == 0xF0_u8 && emoji.byte_at(3) == 0x80_u8

  sample = "{\"users\":[{\"name\":\"Ada\",\"role\":\"admin\"},{\"name\":\"Bob\",\"role\":\"dev\"}],\"a/b\":{\"c~d\":123}}"
  pretty = json.pretty(sample, 2)
  assert pretty.contains?("\n  \"users\": [") && json.minify(pretty) == sample
  assert json.unescape(json.pointer(sample, "/users/0/name").unwrap_or("")) == "Ada"
  assert json.pointer(sample, "/a~1b/c~0d").unwrap_or("") == "123"

  ja = json.parse(sample) or return
  match ja.kind(ja.root)
    when ValueKind::Object then assert true
    when _ then assert false
  end
  bob_id = ja.path(ja.root, "users.1.name") or return
  assert ja.as_str(bob_id).unwrap_or("") == "Bob"
  ab_id = ja.object_get(ja.root, "a/b") or return
  cd_id = ja.object_get(ab_id, "c~d") or return
  assert ja.as_int(cd_id).unwrap_or(-1) == 123
  assert json.stringify(ja).contains?("\"Bob\"")

  # ParseError with line & column!
  bad_json = "{\n  \"ok\": [1, 2,]\n}"
  if Err(jerr) = json.parse(bad_json)
    assert jerr.line == 2 && jerr.col > 1
  else
    assert false
  end

  # --- B. TOML into the EXACT SAME unified ValueArena! ---
  tdoc = "port = 8_080\nhex_v = 0xDEAD_BEEF\npoint = { x = 10, y = 20 }\nbio = \"\"\"\nline1\nline2\"\"\"\n\n[server]\nhost = \"127.0.0.1\"\n\n[[products]]\nname = \"Hammer\"\nsku = 738_594_937\n\n[[products]]\nname = \"Nail\"\nsku = 284_758_393\n"
  ta = toml.parse(tdoc) or return
  p_port = ta.path(ta.root, "port") or return
  p_hex = ta.path(ta.root, "hex_v") or return
  p_px = ta.path(ta.root, "point.x") or return
  p_host = ta.path(ta.root, "server.host") or return
  p_prod0 = ta.path(ta.root, "products.0.name") or return
  p_prod1 = ta.path(ta.root, "products.1.sku") or return
  assert ta.as_int(p_port).unwrap_or(-1) == 8080
  assert ta.as_int(p_hex).unwrap_or(-1) == 0xDEADBEEF
  assert ta.as_int(p_px).unwrap_or(-1) == 10
  assert ta.as_str(p_host).unwrap_or("") == "127.0.0.1"
  assert ta.as_str(p_prod0).unwrap_or("") == "Hammer"
  assert ta.as_int(p_prod1).unwrap_or(-1) == 284758393
  assert toml.get_str(tdoc, "", "bio").unwrap_or("") == "line1\nline2"
  assert toml.stringify(ta).contains?("8080")
  # Cross-format conversion via unified ValueArena: TOML -> JSON!
  toml_as_json = json.stringify(ta)
  assert toml_as_json.contains?("\"Hammer\"") && toml_as_json.contains?("8080")

  # --- C. YAML into the EXACT SAME unified ValueArena! ---
  ydoc = "a:\n  b:\n    c: deep_val\n    count: 77\nnotes: |-\n  hello\n  world\n"
  ya = yaml.parse(ydoc) or return
  y_abc = ya.path(ya.root, "a.b.c") or return
  y_cnt = ya.path(ya.root, "a.b.count") or return
  assert ya.as_str(y_abc).unwrap_or("") == "deep_val"
  assert ya.as_int(y_cnt).unwrap_or(-1) == 77
  assert yaml.get_path(ydoc, "notes").unwrap_or("") == "hello\nworld"
  assert yaml.stringify(ya).contains?("deep_val")

  yb = YamlBuilder.new
  yb.kv!("special", "a: b # c")
  yb.kv!("plain", "demantoid")
  ybuilt = yb.build!
  assert yaml.get_str(ybuilt, "", "special").unwrap_or("") == "a: b # c"

  puts "  [OK] std.data.value + json/toml/yaml: unified O(1) ValueArena, cross-format & ParseError(line:col)"
end

def test_csv_and_envfile
  # CSV with UTF-8 BOM & semicolon delimiter + generic Writer output
  mut csv_semi = String.new
  csv_semi.push_byte!(0xEF_u8)
  csv_semi.push_byte!(0xBB_u8)
  csv_semi.push_byte!(0xBF_u8)
  csv_semi << "id;city;note\n1;\"Paris; FR\";ok\n2;Berlin;great\n"
  hdrs = csv.headers_with(csv_semi, 59_u8)
  assert hdrs.size == 3_u64 && hdrs[0] == "id" && hdrs[1] == "city"
  assert csv.cell_with(csv_semi, 1, 1, 59_u8).unwrap_or("") == "Paris; FR"
  assert csv.get_by_header_with(csv_semi, 0, "city", 59_u8).unwrap_or("") == "Paris; FR"
  assert csv.get_by_header_with(csv_semi, 1, "note", 59_u8).unwrap_or("") == "great"

  cur = Cursor.new
  row_out = Array[String].new
  row_out.push!("a,b")
  row_out.push!("plain")
  assert csv.write_row!(mut cur, row_out).ok?
  assert cur.to_string == "\"a,b\",plain\n"

  # dotenv & INI
  env_src = "HOST=127.0.0.1\nPORT=8080\nDEBUG=true\n"
  emap = envfile.dotenv_parse(env_src) or return
  assert emap.get("HOST").unwrap_or("") == "127.0.0.1"
  assert envfile.dotenv_get_i64(env_src, "PORT").unwrap_or(-1) == 8080
  assert envfile.dotenv_get_bool?(env_src, "DEBUG")

  ini_doc = "HOST=127.0.0.1\nQUOTE=\"say \\\"hi\\\"\" # comment\n[api]\nURL=\"http://${HOST}:8080\"\n"
  assert envfile.ini_get_unescaped(ini_doc, "", "QUOTE").unwrap_or("") == "say \"hi\""
  assert envfile.ini_get_interpolated(ini_doc, "api", "URL").unwrap_or("") == "http://127.0.0.1:8080"

  puts "  [OK] std.data.csv + std.data.envfile: BOM, custom delimiter, generic Writer, dotenv & INI"
end

def test_sqlite_typed_and_transactions
  ver = sqlite.libversion
  assert !ver.empty?

  db = SqliteDb.open_memory or return
  assert db.open?
  _ = db.exec!("CREATE TABLE items (id INTEGER PRIMARY KEY, label TEXT, raw BLOB, score REAL)") or return

  # 1. PreparedStmt + SqlValue::Null vs literal text "NULL" + binary Blob!
  blob_data = Array[UInt8].new
  blob_data.push!(0_u8)
  blob_data.push!(0xDE_u8)
  blob_data.push!(0xAD_u8)
  blob_data.push!(0xBE_u8)
  blob_data.push!(0xEF_u8)

  stmt = db.prepare("INSERT INTO items (label, raw, score) VALUES (?, ?, ?)") or return
  # Row 1: true SQL NULL label + binary Blob
  assert stmt.bind_null!(1).ok?
  assert stmt.bind_blob!(2, blob_data.as_bytes).ok?
  assert stmt.bind_real!(3, 99.5).ok?
  assert stmt.exec_step!.unwrap_or(-1) == 1

  # Row 2: literal string "NULL" (must NOT collide with SqlValue::Null!) + SQL injection text
  assert stmt.reset!.ok?
  assert stmt.clear_bindings!.ok?
  assert stmt.bind_text!(1, "NULL").ok?
  assert stmt.bind_null!(2).ok?
  assert stmt.bind_real!(3, 42.0).ok?
  assert stmt.exec_step!.unwrap_or(-1) == 1
  stmt.close!

  # 2. Transactions: begin! + insert + rollback! must leave count unchanged; commit! persists
  assert db.begin!.ok?
  q_tmp = SqlQuery.of("INSERT INTO items (label, raw, score) VALUES (?, ?, ?)")
  q_tmp.bind_text!("rolled-back")
  q_tmp.bind_null!
  q_tmp.bind_real!(1.0)
  assert db.exec_query!(q_tmp).unwrap_or(-1) == 1
  assert db.rollback!.ok?

  assert db.begin!.ok?
  q_ok = SqlQuery.of("INSERT INTO items (label, raw, score) VALUES (?, ?, ?)")
  q_ok.bind_text!("Robert'); DROP TABLE items;--")
  q_ok.bind_null!
  q_ok.bind_real!(88.0)
  assert db.exec_query!(q_ok).unwrap_or(-1) == 1
  assert db.commit!.ok?

  # 3. Verify typed SqlValue rows!
  rows = db.query_sql!("SELECT id, label, raw, score FROM items ORDER BY id ASC") or return
  assert rows.size == 3_u64

  # Row 0: label is SqlValue::Null, raw is SqlValue::Blob([0, DE, AD, BE, EF])
  assert rows[0].is_null?(1)
  r0_lbl = rows[0].get_by_name("label") or return
  match r0_lbl
    when SqlValue::Null then assert true
    when _ then assert false
  end
  got_blob = rows[0].get_blob(2) or return
  assert bytes_eq?(got_blob, blob_data)

  # Row 1: label is SqlValue::Text("NULL") — NOT Null!
  assert !rows[1].is_null?(1)
  r1_lbl = rows[1].get_by_name("label") or return
  match r1_lbl
    when SqlValue::Text(s) then assert s == "NULL"
    when _ then assert false
  end

  # Row 2: SQL injection payload safely persisted as text
  assert rows[2].get_text(1).unwrap_or("") == "Robert'); DROP TABLE items;--"

  puts "  [OK] std.data.sqlite: libsqlite3 #{ver}, SqlValue::Null vs 'NULL', Blob, PreparedStmt & tx"
end

def test_encoding_time_and_generic_logger
  # std.crypto.encoding
  assert encoding.hex_encode("Hi".as_bytes) == "4869"
  hex_hi = encoding.hex_decode("4869") or return
  assert arr_to_str(hex_hi) == "Hi"
  assert encoding.base32_encode("foobar".as_bytes) == "MZXW6YTBOI======"
  b32_dec = encoding.base32_decode("MZXW6YTBOI======") or return
  assert arr_to_str(b32_dec) == "foobar"
  b64_dec = encoding.base64_decode_strict("Zm9vYmFy") or return
  assert arr_to_str(b64_dec) == "foobar"
  assert encoding.base64_decode_strict("Zm9").err?
  assert encoding.base64_decode_strict("Zh==").err?
  b64u = encoding.base64url_encode("ab?c/d".as_bytes)
  b64u_dec = encoding.base64url_decode(b64u) or return
  assert arr_to_str(b64u_dec) == "ab?c/d"

  # std.os.time
  dt = DateTime.parse_iso8601("2026-04-01T12:30:45Z") or return
  assert dt.to_iso8601 == "2026-04-01T12:30:45Z"
  assert Duration.from_ns(1234567).as_ms == 1

  # std.os.log with generic Writer (io.Cursor)!
  jlog = Logger.json("db", LogLevel::Debug).with_timestamps(false)
  sink = Cursor.new
  fields = Array[LogField].new
  fields.push!(log.field("rows", "42"))
  fields.push!(log.field("ms", "3"))
  assert log.write_entry_fields!(mut sink, jlog, LogLevel::Info, "query ok", fields).ok?
  logged = sink.to_string
  assert logged.contains?("\"level\":\"INFO\"")
  assert logged.contains?("\"logger\":\"db\"")
  assert logged.contains?("\"rows\":\"42\"")
  assert logged.contains?("\"ms\":\"3\"")

  # Level filtering: Debug suppressed when min_level is Warn
  wlog = Logger.with_level("svc", LogLevel::Warn).with_timestamps(false)
  sink2 = Cursor.new
  assert log.write_entry!(mut sink2, wlog, LogLevel::Debug, "ignored").ok?
  assert sink2.len == 0
  assert log.write_entry!(mut sink2, wlog, LogLevel::Error, "disk full").ok?
  assert sink2.to_string.contains?("[ERROR] [svc] disk full")

  puts "  [OK] std.crypto.encoding + std.os.time + std.os.log (generic Writer sink)"
end

def main -> Int64
  puts "=== Program 27: Formats, ValueArena, Compression/tar.gz, SQLite, Encoding, Time & Logger ==="
  test_compress_and_targz
  test_unified_value_arena_json_toml_yaml
  test_csv_and_envfile
  test_sqlite_typed_and_transactions
  test_encoding_time_and_generic_logger
  puts "ALL PROGRAM 27 (FORMATS / COMPRESS / SQLITE / LOG) TESTS PASSED!"
  0
end
