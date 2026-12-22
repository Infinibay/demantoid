# Program 27: Comprehensive Test Suite for Domain 8 — Compression, Archives, Formats, Time, Log & SQLite
# Exercises:
#   - NEW: std.compress (LZ4, RLE, DEFLATE, Gzip, Zlib), std.archive (ustar TAR + zip-slip guard),
#          std.xml (parser + builder + XXE guard), std.cbor (RFC 8949), std.sqlite (SqlQuery + RAII SqliteDb)
#   - UPGRADED: std.json, std.toml, std.yaml, std.csv, std.conf, std.md, std.encoding, std.time, std.log

module StdFormatsCompressDbSuite

import std.compress
import std.archive
import std.xml
import std.cbor
import std.sqlite
import std.json
import std.toml
import std.yaml
import std.csv
import std.conf
import std.md
import std.encoding
import std.time
import std.log

def test_compress
  # Verified kernels
  assert comp_lz4_compress_bound(100) >= 116
  assert comp_zlib_header_valid?(0x78, 0x9C)
  assert !comp_zlib_header_valid?(0x78, 0x00)
  assert comp_gzip_magic_valid?(31, 139, 8)
  assert !comp_gzip_magic_valid?(31, 139, 9)
  assert comp_deflate_nlen_valid?(100, 65435)
  assert !comp_deflate_nlen_valid?(100, 100)
  assert comp_deflate_stored_blocks(0) == 1
  assert comp_deflate_stored_blocks(65535) == 1
  assert comp_deflate_stored_blocks(65536) == 2

  # Build repetitive payload for compression ratio tests
  sb = StringBuf.with_capacity(512)
  r = 0
  while r < 20
    sb << "Demantoid zero-GC verified systems language! "
    r += 1
  end
  payload_str = sb.freeze
  payload = comp_str_to_bytes(payload_str)

  # 1. RLE roundtrip
  rle_in = comp_str_to_bytes("AAAAAAABBBBBBBBCDEFGGGGGGGGGG")
  rle_enc = comp_rle_compress(rle_in)
  assert rle_enc.size < rle_in.size
  rle_dec = comp_rle_decompress(rle_enc, 1024).unwrap
  assert comp_bytes_eq?(rle_in, rle_dec)
  assert comp_rle_decompress(rle_enc, 5).err?

  # 2. LZ4 block roundtrip (repetitive + short + empty + corruption check)
  lz4_empty = comp_lz4_compress(Array[UInt8].new)
  assert comp_lz4_decompress(lz4_empty, 64).unwrap.size == 0_u64

  lz4_short = comp_lz4_compress_str("hello")
  assert comp_bytes_to_string(comp_lz4_decompress(lz4_short, 64).unwrap) == "hello"

  lz4_comp = comp_lz4_compress(payload)
  assert lz4_comp.size < payload.size
  lz4_back = comp_lz4_decompress(lz4_comp, 4096).unwrap
  assert comp_bytes_eq?(payload, lz4_back)
  assert comp_bytes_to_string(lz4_back) == payload_str
  assert comp_lz4_decompress(lz4_comp, 10).err?

  # 3. DEFLATE stored & fixed-Huffman LZ77 roundtrip
  def_stored = comp_deflate_store(payload)
  assert comp_bytes_eq?(payload, comp_deflate_decompress(def_stored, 4096).unwrap)

  def_lz77 = comp_deflate_compress(payload)
  assert def_lz77.size < payload.size
  assert comp_bytes_eq?(payload, comp_deflate_decompress(def_lz77, 4096).unwrap)

  # 4. Gzip RFC 1952 roundtrip + CRC32 tamper detection
  gz = comp_gzip_compress(payload)
  assert gz[0] == 0x1F_u8 && gz[1] == 0x8B_u8 && gz[2] == 8_u8
  assert gz.size < payload.size
  gz_back = comp_gzip_decompress(gz, 4096).unwrap
  assert comp_bytes_eq?(payload, gz_back)

  # Flip a bit in the CRC32 trailer -> must reject
  gz_bad = Array[UInt8].with_capacity(gz.size.to_int)
  gi = 0
  while gi < gz.size.to_int
    gz_bad.push!(gz[gi])
    gi += 1
  end
  gz_bad[gz_bad.size.to_int - 6] = gz_bad[gz_bad.size.to_int - 6] ^ 1_u8
  assert comp_gzip_decompress(gz_bad, 4096).err?

  # 5. Zlib RFC 1950 roundtrip + Adler32 tamper detection
  zl = comp_zlib_compress(payload)
  assert zl[0] == 0x78_u8 && zl[1] == 0x9C_u8
  assert zl.size < payload.size
  zl_back = comp_zlib_decompress(zl, 4096).unwrap
  assert comp_bytes_eq?(payload, zl_back)

  zl_bad = Array[UInt8].with_capacity(zl.size.to_int)
  zi = 0
  while zi < zl.size.to_int
    zl_bad.push!(zl[zi])
    zi += 1
  end
  zl_bad[zl_bad.size.to_int - 1] = zl_bad[zl_bad.size.to_int - 1] ^ 1_u8
  assert comp_zlib_decompress(zl_bad, 4096).err?

  puts "  [OK] std.compress (LZ4=#{lz4_comp.size}B, gzip=#{gz.size}B, zlib=#{zl.size}B from #{payload.size}B)"
end

def test_archive
  # Verified 512-byte alignment kernels
  assert arch_tar_pad_size(0) == 0
  assert arch_tar_pad_size(1) == 511
  assert arch_tar_pad_size(512) == 0
  assert arch_tar_pad_size(513) == 511
  assert arch_tar_aligned_size(100) == 512
  assert arch_tar_aligned_size(1024) == 1024
  assert arch_tar_blocks(0) == 0
  assert arch_tar_blocks(1) == 1
  assert arch_tar_blocks(513) == 2

  # Zip-slip path safety checks
  assert arch_is_safe_path?("src/main.dm")
  assert arch_is_safe_path?("docs/readme..md")
  assert !arch_is_safe_path?("")
  assert !arch_is_safe_path?("/etc/passwd")
  assert !arch_is_safe_path?("../secret.txt")
  assert !arch_is_safe_path?("a/../../etc/shadow")
  assert !arch_is_safe_path?("dir/..")
  assert !arch_is_safe_path?("..\\evil.txt")
  assert !arch_is_safe_path?("C:windows")

  # Create valid POSIX ustar archive
  entries = Array[TarEntry].new
  entries.push!(TarEntry.dir("pkg"))
  entries.push!(TarEntry.text_file("pkg/hello.txt", "Hello from Demantoid TAR!"))
  entries.push!(TarEntry.text_file("pkg/data.json", "{\"ok\":true}"))
  tar_bytes = arch_tar_create(entries).unwrap
  assert tar_bytes.size.to_int % 512 == 0

  names = arch_tar_list(tar_bytes).unwrap
  assert names.size == 3_u64
  assert names[0] == "pkg"
  assert names[1] == "pkg/hello.txt"
  assert names[2] == "pkg/data.json"

  extracted = arch_tar_extract_entry(tar_bytes, "pkg/hello.txt").unwrap
  assert !extracted.is_dir?
  assert extracted.data_as_string == "Hello from Demantoid TAR!"
  assert arch_tar_extract_entry(tar_bytes, "pkg/missing.txt").err?

  all_back = arch_tar_read_all(tar_bytes).unwrap
  assert all_back.size == 3_u64
  assert all_back[0].is_dir?
  assert all_back[2].data_as_string == "{\"ok\":true}"

  # Writer rejects traversal paths
  bad_entries = Array[TarEntry].new
  bad_entries.push!(TarEntry.text_file("../escape.txt", "pwned"))
  assert arch_tar_create(bad_entries).err?

  # Reader rejects malicious archive containing "../escape.txt" even with valid checksum!
  evil_hdr = Array[UInt8].with_capacity(1536)
  ei = 0
  while ei < 1536
    evil_hdr.push!(0_u8)
    ei += 1
  end
  evil_name = "../escape.txt"
  ni = 0
  while ni < evil_name.size.to_int
    evil_hdr[ni] = evil_name.byte_at(ni)
    ni += 1
  end
  # Put spaces in checksum field 148..156 and compute valid octal checksum
  ci = 148
  while ci < 156
    evil_hdr[ci] = 32_u8
    ci += 1
  end
  csum = 0
  ki = 0
  while ki < 512
    csum += evil_hdr[ki].to_i64
    ki += 1
  end
  # Write 6 octal digits + NUL + space at 148..156
  v = csum
  di = 5
  while di >= 0
    evil_hdr[148 + di] = (48 + (v % 8)).to_u8
    v = v / 8
    di -= 1
  end
  evil_hdr[154] = 0_u8
  evil_hdr[155] = 32_u8

  assert arch_tar_list(evil_hdr).err?
  assert arch_tar_read_all(evil_hdr).err?
  puts "  [OK] std.archive (ustar TAR roundtrip + zip-slip rejection verified)"
end

def test_xml
  assert xml_depth_valid?(0, 128)
  assert !xml_depth_valid?(129, 128)
  assert xml_is_name_start_byte?(65)
  assert xml_is_name_byte?(45)

  xb = XmlBuilder.new
  xb.prolog!
  xb.open_start!("catalog")
  xb.attr!("version", "1.0")
  xb.open_end!
  xb.comment!("Generated safely")
  xb.open_start!("item")
  xb.attr!("id", "42")
  xb.attr!("label", "A & \"B\" <C>")
  xb.open_end!
  xb.text!("Price < $10 & 'fresh'")
  xb.close!("item")
  xb.open_start!("empty")
  xb.attr!("flag", "yes")
  xb.open_self_close!
  xb.close!("catalog")
  doc = xb.build!

  nodes = xml_parse_tags(doc).unwrap
  assert nodes.size == 3_u64
  assert nodes[0].tag == "catalog"
  assert xml_attr(nodes[0], "version").unwrap == "1.0"
  assert nodes[1].tag == "item"
  assert xml_attr(nodes[1], "id").unwrap == "42"
  assert xml_attr(nodes[1], "label").unwrap == "A & \"B\" <C>"
  assert nodes[1].text == "Price < $10 & 'fresh'"
  assert nodes[2].tag == "empty"
  assert nodes[2].self_closing
  assert xml_attr_or(nodes[2], "missing", "def") == "def"

  assert xml_text(doc, "item").unwrap.unwrap == "Price < $10 & 'fresh'"

  # CDATA and numeric entity decoding
  cdata_xml = "<note><![CDATA[1 < 2 & 3 > 0]]></note>"
  assert xml_text(cdata_xml, "note").unwrap.unwrap == "1 < 2 & 3 > 0"
  assert xml_unescape("&#65;&#x42;") == "AB"

  # XXE / DTD MUST be rejected!
  xxe1 = "<?xml version=\"1.0\"?><!DOCTYPE foo [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]><root>&xxe;</root>"
  xxe2 = "<root><!entity bomb \"lol\"></root>"
  assert xml_parse_tags(xxe1).err?
  assert xml_text(xxe1, "root").err?
  assert xml_parse_tags(xxe2).err?
  assert xml_parse_tags("<a><b></a></b>").err?
  assert xml_parse_tags("<a>unclosed").err?
  puts "  [OK] std.xml (builder, parser, escaping, CDATA, XXE rejection verified)"
end

def test_cbor
  # Verified packing kernels
  assert cbor_pack_head(0, 23) == 23
  assert cbor_pack_head(7, 21) == 0xF5
  assert cbor_head_major(0xF5) == 7
  assert cbor_head_ai(0xF5) == 21
  assert cbor_nint_encode_arg(-100) == 99
  assert cbor_nint_decode(99) == -100

  enc = CborEncoder.new
  enc.write_map_len!(5_u64)
  enc.write_text!("uint")
  enc.write_uint!(1000000_u64)
  enc.write_text!("nint")
  enc.write_int!(-50000)
  enc.write_text!("flag")
  enc.write_bool!(true)
  enc.write_text!("nil")
  enc.write_null!
  enc.write_text!("arr")
  enc.write_array_len!(3_u64)
  enc.write_bytes!(comp_str_to_bytes("BIN"))
  enc.write_f64!(3.141592653589793)
  enc.write_f64!(-42.25)

  raw = enc.finish!
  dec = CborDecoder.from_bytes(raw)
  assert dec.read_map_len!.unwrap == 5_u64
  assert dec.read_text!.unwrap == "uint"
  assert dec.read_uint!.unwrap == 1000000_u64
  assert dec.read_text!.unwrap == "nint"
  assert dec.read_int!.unwrap == -50000
  assert dec.read_text!.unwrap == "flag"
  assert dec.read_bool!.unwrap
  assert dec.read_text!.unwrap == "nil"
  assert dec.read_null!.unwrap
  assert dec.read_text!.unwrap == "arr"
  assert dec.read_array_len!.unwrap == 3_u64
  b_out = dec.read_bytes!.unwrap
  assert comp_bytes_to_string(b_out) == "BIN"
  pi = dec.read_f64!.unwrap
  assert pi > 3.14159265 && pi < 3.14159266
  neg_f = dec.read_f64!.unwrap
  assert neg_f == -42.25
  assert dec.eof?

  # Known RFC 8949 single-byte encodings
  e2 = CborEncoder.new
  e2.write_uint!(0_u64)
  e2.write_int!(-1)
  e2.write_bool!(false)
  e2.write_bool!(true)
  e2.write_null!
  b2 = e2.finish!
  assert b2[0] == 0x00_u8 && b2[1] == 0x20_u8 && b2[2] == 0xF4_u8 && b2[3] == 0xF5_u8 && b2[4] == 0xF6_u8
  puts "  [OK] std.cbor (RFC 8949 roundtrip: #{raw.size}B encoded)"
end

def test_sqlite
  assert sql_is_ok_code?(0)
  assert sql_is_row_code?(100)
  assert sql_is_done_code?(101)
  assert sql_param_index_valid?(1, 3)
  assert !sql_param_index_valid?(0, 3)

  assert sql_ident_safe?("users_table_1")
  assert !sql_ident_safe?("users; DROP TABLE users")
  assert !sql_ident_safe?("1bad")

  # Placeholder counting ignores '?' inside SQL string literals
  assert sql_placeholder_count("SELECT * FROM t WHERE a = ? AND b = '?' AND c = ?") == 2
  assert sql_placeholder_count("SELECT * FROM t WHERE a = $1 AND b = $2") == 2

  ver = sql_libversion
  assert !ver.empty?

  # Real RAII SQLite3 in-memory database (`impl Drop` closes automatically on exit)
  db = SqliteDb.open(":memory:").unwrap
  assert db.open?
  _r1 = db.exec!("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL, score REAL, bio TEXT)").unwrap

  # Parameterized INSERT with SQL injection attempt safely bound as plain text!
  q1 = SqlQuery.of("INSERT INTO users (name, score, bio) VALUES (?, ?, ?)")
  q1.bind_text!("Ada Lovelace")
  q1.bind_real!(99.5)
  q1.bind_text!("First programmer")
  assert db.exec_query!(q1).unwrap == 1
  assert db.last_insert_rowid == 1

  q2 = SqlQuery.of("INSERT INTO users (name, score, bio) VALUES (?, ?, ?)")
  q2.bind_text!("Robert'); DROP TABLE users;--")
  q2.bind_real!(88.0)
  q2.bind_null!
  assert db.exec_query!(q2).unwrap == 1

  # Mismatched parameter count rejected before hitting SQLite
  bad_q = SqlQuery.of("SELECT * FROM users WHERE id = ? AND name = ?")
  bad_q.bind_int!(1)
  assert db.query_rows!(bad_q).err?

  # Parameterized SELECT
  qsel = SqlQuery.of("SELECT id, name, bio FROM users ORDER BY id ASC")
  rows = db.query_rows!(qsel).unwrap
  assert rows.size == 2_u64
  assert rows[0].get_by_name("name").unwrap == "Ada Lovelace"
  assert rows[0].get_i64(0, -1) == 1
  assert rows[1].get_by_name("name").unwrap == "Robert'); DROP TABLE users;--"
  assert rows[1].get_by_name("bio").unwrap == "NULL"

  puts "  [OK] std.sqlite (libsqlite3 #{ver}, parameterized queries + RAII Drop verified)"
end

def test_json_v2
  # UTF-16 surrogate pair unescaping: \uD83D\uDE00 -> U+1F600 (F0 9F 98 80)
  emoji = json_unescape("\"\\uD83D\\uDE00\"")
  assert emoji.size == 4_u64
  assert emoji.byte_at(0) == 0xF0_u8
  assert emoji.byte_at(1) == 0x9F_u8
  assert emoji.byte_at(2) == 0x98_u8
  assert emoji.byte_at(3) == 0x80_u8

  sample = "{\"users\":[{\"name\":\"Ada\",\"role\":\"admin\"},{\"name\":\"Bob\",\"role\":\"dev\"}],\"a/b\":{\"c~d\":123}}"
  pretty = json_pretty(sample, 2)
  assert pretty.contains?("\n  \"users\": [")
  assert json_minify(pretty) == sample

  # RFC 6901 JSON Pointer
  assert json_unescape(json_pointer(sample, "/users/0/name")) == "Ada"
  assert json_unescape(json_pointer(sample, "/users/1/role")) == "dev"
  assert json_pointer(sample, "/a~1b/c~0d") == "123"
  assert json_pointer(sample, "") == sample
  assert json_pointer(sample, "/users/99/name") == ""

  # Offset-reporting validator
  assert json_validate_err(sample).ok?
  bad_res = json_validate_err("{\"ok\": [1, 2,]}")
  assert bad_res.err?
  assert bad_res.unwrap_err.contains?("byte")

  # Flat-arena DOM
  dom = json_parse_dom(sample).unwrap
  assert dom[0].kind == JsonKind::Object
  users_idx = json_dom_get_child(dom, 0, "users")
  assert users_idx > 0 && dom[users_idx].kind == JsonKind::Array && dom[users_idx].child_count == 2
  u1 = json_dom_array_at(dom, users_idx, 1)
  u1_name = json_dom_get_child(dom, u1, "name")
  assert dom[u1_name].str_val == "Bob"
  ab = json_dom_get_child(dom, 0, "a/b")
  cd = json_dom_get_child(dom, ab, "c~d")
  assert dom[cd].kind == JsonKind::Number && dom[cd].num_val == 123.0

  puts "  [OK] std.json v2 (UTF-16 surrogates, pretty/minify, RFC 6901 pointer, validate_err, DOM)"
end

def test_toml_yaml_csv_conf_v2
  # TOML v1.0
  tdoc = "port = 8_080\nhex_v = 0xDEAD_BEEF\noct_v = 0o755\nbin_v = 0b1010_0101\na.b = 42\npoint = { x = 10, y = 20 }\nbio = \"\"\"\nline1\nline2\"\"\"\n\n[[products]]\nname = \"Hammer\"\nsku = 738_594_937\n\n[[products]]\nname = \"Nail\"\nsku = 284_758_393\n"
  assert toml_get_i64(tdoc, "", "port", 0) == 8080
  assert toml_get_i64(tdoc, "", "hex_v", 0) == 0xDEADBEEF
  assert toml_get_i64(tdoc, "", "oct_v", 0) == 493
  assert toml_get_i64(tdoc, "", "bin_v", 0) == 165
  assert toml_get_i64(tdoc, "a", "b", 0) == 42
  assert toml_get_i64(tdoc, "point", "x", 0) == 10
  assert toml_get_i64(tdoc, "point", "y", 0) == 20
  assert toml_get_str(tdoc, "", "bio") == "line1\nline2"
  assert toml_array_table_count(tdoc, "products") == 2
  assert toml_array_table_get_str(tdoc, "products", 0, "name") == "Hammer"
  assert toml_array_table_get_i64(tdoc, "products", 1, "sku", 0) == 284758393

  # YAML v2: multi-level dotted paths + block scalars + safe quoting
  ydoc = "a:\n  b:\n    c: deep_val\n    count: 77\nnotes: |-\n  hello\n  world\nsummary: >-\n  folded\n  line\n"
  assert yaml_get_path(ydoc, "a.b.c") == "deep_val"
  assert yaml_get_path_i64(ydoc, "a.b.count", 0) == 77
  assert yaml_get_path(ydoc, "notes") == "hello\nworld"
  assert yaml_get_path(ydoc, "summary") == "folded line"

  yb = YamlBuilder.new
  yb.kv!("special", "a: b # c")
  yb.kv!("plain", "demantoid")
  ybuilt = yb.build!
  assert yaml_get(ybuilt, "", "special") == "a: b # c"
  assert yaml_get(ybuilt, "", "plain") == "demantoid"

  # CSV v2: UTF-8 BOM + custom delimiter ';'
  bom_buf = StringBuf.new
  bom_buf.push_byte!(0xEF_u8)
  bom_buf.push_byte!(0xBB_u8)
  bom_buf.push_byte!(0xBF_u8)
  bom_buf << "id;city;note\n1;\"Paris; FR\";ok\n2;Berlin;great\n"
  csv_semi = bom_buf.freeze
  hdrs = csv_headers_with(csv_semi, 59_u8)
  assert hdrs.size == 3_u64 && hdrs[0] == "id" && hdrs[1] == "city"
  assert csv_cell_with(csv_semi, 1, 1, 59_u8) == "Paris; FR"
  assert csv_get_by_header_with(csv_semi, 0, "city", 59_u8) == "Paris; FR"
  assert csv_get_by_header_with(csv_semi, 1, "note", 59_u8) == "great"

  # CONF v2: conf_get_or with "", \" escapes, ${VAR} interpolation
  cdoc = "HOST=127.0.0.1\nEMPTY=\"\"\nQUOTE=\"say \\\"hi\\\"\" # comment\n[api]\nURL=\"http://${HOST}:8080\"\n"
  assert conf_get_or(cdoc, "", "EMPTY", "fallback") == ""
  assert conf_get_or(cdoc, "", "MISSING", "fallback") == "fallback"
  assert conf_get_unescaped(cdoc, "", "QUOTE") == "say \"hi\""
  assert conf_get_interpolated(cdoc, "api", "URL") == "http://127.0.0.1:8080"

  puts "  [OK] std.toml + std.yaml + std.csv + std.conf v2 upgrades verified"
end

def test_md_encoding_time_log_v2
  # Markdown v2: images, nested inline spans, GFM tables, task lists, control-char URL hardening
  assert !md_is_safe_url?("java\tscript:alert(1)")
  assert !md_is_safe_url?(" \nJavaScript:evil()")
  assert md_is_safe_url?("https://demantoid.dev/logo.png")

  md_doc = "![Logo](https://demantoid.dev/logo.png)\n\n**bold with *italic* and `code`**\n\n| Name | Lang |\n| --- | --- |\n| Core | **Demantoid** |\n\n- [x] Ship v1\n- [ ] Nap\n"
  html = md_to_html(md_doc)
  assert html.contains?("<img src=\"https://demantoid.dev/logo.png\" alt=\"Logo\">")
  assert html.contains?("<strong>bold with <em>italic</em> and <code>code</code></strong>")
  assert html.contains?("<table><thead><tr><th>Name</th><th>Lang</th></tr></thead><tbody>")
  assert html.contains?("<td><strong>Demantoid</strong></td>")
  assert html.contains?("<input type=\"checkbox\" checked disabled> Ship v1")
  assert html.contains?("<input type=\"checkbox\" disabled> Nap")

  # Encoding v2: Base32, Base58, strict Base64, LEB128 varint
  assert base32_encode("foobar".bytes) == "MZXW6YTBOI======"
  b32_dec = base32_decode("MZXW6YTBOI======").unwrap
  assert comp_bytes_to_string(b32_dec) == "foobar"

  assert base58_encode("Hello World!".bytes) == "2NEpo7TZRRrLZSi2U"
  b58_dec = base58_decode("2NEpo7TZRRrLZSi2U").unwrap
  assert comp_bytes_to_string(b58_dec) == "Hello World!"

  # Base58 preserves leading zero bytes as '1'
  zbuf = StringBuf.new
  zbuf.push_byte!(0_u8)
  zbuf.push_byte!(0_u8)
  zbuf.push_byte!(65_u8)
  z58 = base58_encode(zbuf.freeze.bytes)
  assert z58.starts_with?("11")
  z58_back = base58_decode(z58).unwrap
  assert z58_back.size == 3_u64 && z58_back[0] == 0_u8 && z58_back[1] == 0_u8 && z58_back[2] == 65_u8

  # Strict Base64
  assert comp_bytes_to_string(base64_decode_strict("Zm9vYmFy").unwrap) == "foobar"
  assert base64_decode_strict("Zm9").err?
  assert base64_decode_strict("Zh==").err? # non-canonical trailing bits

  # LEB128 unsigned & ZigZag signed varint
  v_enc = varint_encode(624485_u64)
  assert v_enc.size == 3_u64 && v_enc[0] == 0xE5_u8 && v_enc[1] == 0x8E_u8 && v_enc[2] == 0x26_u8
  v_dec = varint_decode(v_enc, 0).unwrap
  assert v_dec.value == 624485_u64 && v_dec.bytes_read == 3
  assert varint_decode_signed(varint_encode_signed(-123456), 0).unwrap == -123456

  # Time v2: ISO-8601 parse, weekday, add_secs, Duration ns, time_sleep_ms
  dt = utc_parse_iso8601("2026-04-01T12:30:45Z").unwrap
  assert dt.year == 2026 && dt.month == 4 && dt.day == 1 && dt.hour == 12 && dt.min == 30 && dt.sec == 45
  assert dt.to_iso8601 == "2026-04-01T12:30:45Z"
  dt_tz = utc_parse_iso8601("2026-04-01T14:30:45+02:00").unwrap
  assert dt_tz.to_unix == dt.to_unix
  assert utc_parse_iso8601("2025-02-29T00:00:00Z").err?

  epoch_dt = utc_from_unix(0)
  assert epoch_dt.weekday == 4 && epoch_dt.weekday_name == "Thursday"
  assert epoch_dt.add_secs(86400).to_iso8601 == "1970-01-02T00:00:00Z"

  dns = Duration.from_ns(1234567)
  assert dns.as_ns == 1234567 && dns.as_ms == 1
  sw = Stopwatch.start
  time_sleep_ms(10)
  assert sw.elapsed_ms >= 5

  # Log v2: Trace/Fatal, ISO-8601 timestamps, LogRecord multi-KV, <0x20 JSON escaping, file sink
  assert log_level_code(LogLevel::Trace) == -1
  assert log_level_code(LogLevel::Fatal) == 4
  assert log_level_name(-1) == "TRACE"
  assert log_level_name(4) == "FATAL"

  rec = LogRecord.with_timestamp(1, "db", "query ok", "2026-04-01T00:00:00Z")
  rec.field!("rows", "42")
  rec.field!("ms", "3")
  assert rec.format_text == "2026-04-01T00:00:00Z [INFO] [db] query ok rows=42 ms=3"
  jrec = rec.format_json
  assert jrec.contains?("\"ts\":\"2026-04-01T00:00:00Z\"")
  assert jrec.contains?("\"rows\":\"42\"")
  assert jrec.contains?("\"ms\":\"3\"")

  # Control byte < 0x20 JSON escaping
  ctrl_sb = StringBuf.new
  ctrl_sb << "esc"
  ctrl_sb.push_byte!(1_u8)
  ctrl_sb.push_byte!(27_u8)
  jlog = Logger.json("sec", -1)
  escaped_line = jlog.format_line(4, ctrl_sb.freeze)
  assert escaped_line.contains?("\"level\":\"FATAL\"")
  assert escaped_line.contains?("\\u0001\\u001b")

  # File-append sink
  tmp_log = "/tmp/demantoid_test_27_log.txt"
  File.remove(tmp_log)
  flog = Logger.with_level("sink", -1).with_file(tmp_log).with_timestamps(true)
  flog.trace!("boot trace")
  flog.fatal!("fatal test")
  content = File.read(tmp_log)
  File.remove(tmp_log)
  assert content.contains?("[TRACE] [sink] boot trace")
  assert content.contains?("[FATAL] [sink] fatal test")

  puts "  [OK] std.md + std.encoding + std.time + std.log v2 upgrades verified"
end

def main -> Int64
  puts "=== Program 27: Formats, Compression, Archives, XML, CBOR, Time, Log & SQLite ==="
  test_compress
  test_archive
  test_xml
  test_cbor
  test_sqlite
  test_json_v2
  test_toml_yaml_csv_conf_v2
  test_md_encoding_time_log_v2
  puts "ALL PROGRAM 27 TESTS PASSED!"
  0
end
