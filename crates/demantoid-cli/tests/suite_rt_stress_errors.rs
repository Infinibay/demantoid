//! Comprehensive runtime error-path, malformed-input, OS/IO/FD/Net edge-case,
//! high-contention multithreaded concurrency, and memory/`Drop` lifecycle stress suite
//! for `crates/demantoid-rt` and `std/`.
//!
//! Every test compiles a standalone Demantoid program to a native binary via `dm build`,
//! executes it directly, asserts exact deterministic output, and cleans up all temp files
//! via RAII guards so tests run safely in parallel with zero leaks.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static STRESS_SEQ: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

fn unique_tag(name: &str) -> String {
    let seq = STRESS_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("dm_rt_stress_{}_{}_{}", std::process::id(), seq, name)
}

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(unique_tag(name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp stress test dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn build_and_run(name: &str, src: &str) -> String {
    let root = repo_root();
    let dm = dm_bin();
    let tmp = TempDirGuard::new(name);
    let src_path = tmp.path().join(format!("{name}.dm"));
    let bin_ext = if cfg!(windows) { ".exe" } else { "" };
    let bin_path = tmp.path().join(format!("{name}_bin{bin_ext}"));

    fs::write(&src_path, src).expect("write temp .dm source");

    let build = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            src_path.to_str().unwrap(),
            "-o",
            bin_path.to_str().unwrap(),
        ])
        .output()
        .expect("invoke dm build");

    assert!(
        build.status.success(),
        "dm build failed for `{name}`:\n--- stdout ---\n{}\n--- stderr ---\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr),
    );
    assert!(
        bin_path.is_file(),
        "expected native binary at {}",
        bin_path.display()
    );

    let run = Command::new(&bin_path)
        .output()
        .expect("execute compiled Demantoid binary");
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();

    assert!(
        run.status.success(),
        "native binary `{name}` exited non-zero ({:?}):\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
        run.status.code(),
    );
    stdout.trim().to_string()
}

// ============================================================================
// Section 1: Malformed / Hostile Decoder Inputs (28 tests)
// ============================================================================

#[test]
fn malformed_compress_deflate_empty_truncated_garbage_oversized() {
    let out = build_and_run(
        "malformed_deflate",
        r#"module MalformedDeflate

import std.io.compress

def main -> Int64
  # 1. Empty input
  empty = Array[UInt8].new
  assert compress.deflate_decompress(empty, 4096).err?

  # 2. Invalid reserved block type (btype == 3 => bits 0b111 = 0x07)
  bad_btype = [0x07_u8, 0x00_u8]
  assert compress.deflate_decompress(bad_btype, 4096).err?

  # 3. Stored block with mismatched LEN/NLEN
  bad_stored = [0x01_u8, 0x05_u8, 0x00_u8, 0x00_u8, 0x00_u8, 1_u8, 2_u8]
  assert compress.deflate_decompress(bad_stored, 4096).err?

  # 4. Valid DEFLATE truncated mid-stream
  mut sb = String.new
  i = 0
  while i < 30
    sb.push!("repeated_deflate_payload_0123456789_")
    i += 1
  end
  payload = sb.as_bytes.to_array
  valid = compress.deflate_compress(payload)
  trunc = Array[UInt8].new
  j = 0
  while j < (valid.size.to_int / 2)
    trunc.push!(valid[j])
    j += 1
  end
  assert compress.deflate_decompress(trunc, 65536).err?

  # 5. Bomb protection: max_out smaller than actual uncompressed output
  assert compress.deflate_decompress(valid, 32).err?

  # 6. Random garbage bytes (deterministic)
  garbage = [0xFF_u8, 0xFE_u8, 0xAA_u8, 0x55_u8, 0x13_u8, 0x37_u8, 0x99_u8, 0x04_u8]
  assert compress.deflate_decompress(garbage, 4096).err?

  puts "MALFORMED_DEFLATE_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_DEFLATE_OK");
}

#[test]
fn malformed_compress_gzip_bad_magic_truncated_crc_isize_oversized() {
    let out = build_and_run(
        "malformed_gzip",
        r#"module MalformedGzip

import std.io.compress

def main -> Int64
  # Empty & short
  assert compress.gzip_decompress(Array[UInt8].new, 4096).err?
  assert compress.gzip_decompress([0x1F_u8, 0x8B_u8, 0x08_u8], 4096).err?

  # Bad magic
  bad_magic = [0x00_u8, 0x00_u8, 0x08_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x03_u8, 0x03_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x00_u8]
  assert compress.gzip_decompress(bad_magic, 4096).err?

  # Valid gzip -> corrupt CRC, corrupt ISIZE, truncate trailer, exceed max_out
  data = "gzip-integrity-test-payload-repeated-repeated-repeated".as_bytes.to_array
  gz = compress.gzip_compress(data)
  n = gz.size.to_int

  bad_crc = gz
  bad_crc[n - 6] = bad_crc[n - 6] ^ 0x40_u8
  assert compress.gzip_decompress(bad_crc, 4096).err?

  bad_isize = gz
  bad_isize[n - 1] = bad_isize[n - 1] ^ 0x01_u8
  assert compress.gzip_decompress(bad_isize, 4096).err?

  trunc = Array[UInt8].new
  i = 0
  while i < n - 4
    trunc.push!(gz[i])
    i += 1
  end
  assert compress.gzip_decompress(trunc, 4096).err?
  assert compress.gzip_decompress(gz, 8).err?

  puts "MALFORMED_GZIP_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_GZIP_OK");
}

#[test]
fn malformed_compress_zlib_bad_cmf_flg_adler32_truncated_oversized() {
    let out = build_and_run(
        "malformed_zlib",
        r#"module MalformedZlib

import std.io.compress

def main -> Int64
  assert compress.zlib_decompress(Array[UInt8].new, 4096).err?
  assert compress.zlib_decompress([0x78_u8, 0x9C_u8], 4096).err?

  # Bad header checksum (CMF*256 + FLG not divisible by 31)
  assert compress.zlib_decompress([0x78_u8, 0x9D_u8, 0x03_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x00_u8, 0x01_u8], 4096).err?

  data = "zlib-integrity-payload-0123456789-0123456789".as_bytes.to_array
  zl = compress.zlib_compress(data)
  n = zl.size.to_int

  # Corrupted Adler-32 trailer
  bad_adler = zl
  bad_adler[n - 2] = bad_adler[n - 2] ^ 0x80_u8
  assert compress.zlib_decompress(bad_adler, 4096).err?

  # Truncated trailer & max_out cap
  trunc = Array[UInt8].new
  i = 0
  while i < n - 3
    trunc.push!(zl[i])
    i += 1
  end
  assert compress.zlib_decompress(trunc, 4096).err?
  assert compress.zlib_decompress(zl, 10).err?

  puts "MALFORMED_ZLIB_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_ZLIB_OK");
}

#[test]
fn malformed_compress_lz4_empty_truncated_bad_offset_oversized() {
    let out = build_and_run(
        "malformed_lz4",
        r#"module MalformedLz4

import std.io.compress

def main -> Int64
  # Literal length claims 10 bytes, only 2 bytes follow
  trunc_lit = [0xA0_u8, 65_u8, 66_u8]
  assert compress.lz4_decompress(trunc_lit, 4096).err?

  # Match offset == 0 (invalid in LZ4)
  zero_off = [0x10_u8, 65_u8, 0x00_u8, 0x00_u8]
  assert compress.lz4_decompress(zero_off, 4096).err?

  # Match offset larger than already-emitted output
  oob_off = [0x10_u8, 65_u8, 0x50_u8, 0x00_u8]
  assert compress.lz4_decompress(oob_off, 4096).err?

  # Oversized output bomb exceeds max_out
  mut sb = String.new
  i = 0
  while i < 50
    sb.push!("AAAAAAAAAAAAAAAA")
    i += 1
  end
  comp = compress.lz4_compress(sb.as_bytes.to_array)
  assert compress.lz4_decompress(comp, 32).err?

  puts "MALFORMED_LZ4_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_LZ4_OK");
}

#[test]
fn malformed_compress_rle_truncated_and_oversized() {
    let out = build_and_run(
        "malformed_rle",
        r#"module MalformedRle

import std.io.compress

def main -> Int64
  mut sb = String.new
  i = 0
  while i < 40
    sb.push!("ZZZZZZZZZZ")
    i += 1
  end
  comp = compress.rle_compress(sb.as_bytes.to_array)
  # Exceed max_out
  assert compress.rle_decompress(comp, 16).err?

  # Truncate compressed stream to 1 byte (incomplete control header)
  trunc = [comp[0]]
  assert compress.rle_decompress(trunc, 4096).err?

  puts "MALFORMED_RLE_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_RLE_OK");
}

#[test]
fn malformed_compress_tar_truncated_bad_checksum_bad_octal_and_typeflag() {
    let out = build_and_run(
        "malformed_tar",
        r#"module MalformedTar

import std.io.compress

def main -> Int64
  # 1. Shorter than 512 bytes
  assert compress.tar_unpack([1_u8, 2_u8, 3_u8]).err?

  # Build valid archive first, then corrupt header fields
  entries = [TarEntry.text_file("safe/file.txt", "hello-tar")]
  valid = compress.tar_pack(entries) or return 1

  # 2. Bad header checksum (flip byte in filename without updating checksum)
  bad_chk = valid
  bad_chk[0] = 88_u8 # 'X'
  assert compress.tar_unpack(bad_chk).err?

  # 3. Truncated payload (cut off after 512-byte header)
  trunc = Array[UInt8].new
  i = 0
  while i < 516
    trunc.push!(valid[i])
    i += 1
  end
  assert compress.tar_unpack(trunc).err?

  # 4. Non-octal garbage block (512 non-zero bytes with bad checksum)
  garbage = Array[UInt8].new
  j = 0
  while j < 512
    garbage.push!(0xAB_u8)
    j += 1
  end
  assert compress.tar_unpack(garbage).err?

  puts "MALFORMED_TAR_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_TAR_OK");
}

#[test]
fn malformed_compress_tar_zip_slip_and_targz_corrupt() {
    let out = build_and_run(
        "malformed_tar_zipslip",
        r#"module MalformedTarZipSlip

import std.io.compress

def main -> Int64
  # Path traversal guards
  assert !compress.tar_safe_path?("../../etc/passwd")
  assert !compress.tar_safe_path?("/etc/passwd")
  assert !compress.tar_safe_path?("foo/../../bar")
  assert !compress.tar_safe_path?("")
  assert !compress.tar_safe_path?("..")

  # tar_pack rejects unsafe path
  evil1 = [TarEntry.text_file("../../evil.txt", "pwn")]
  assert compress.tar_pack(evil1).err?
  evil2 = [TarEntry.text_file("/abs/evil.txt", "pwn")]
  assert compress.tar_pack(evil2).err?

  # Corrupt TAR.GZ rejected cleanly
  assert compress.targz_unpack([0x1F_u8, 0x8B_u8, 0xFF_u8, 0x00_u8], 65536).err?

  # Valid TAR.GZ with tiny max_out rejected
  ok_tgz = compress.targz_pack([TarEntry.text_file("a.txt", "content")]) or return 1
  assert compress.targz_unpack(ok_tgz, 128).err?

  puts "MALFORMED_ZIPSLIP_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_ZIPSLIP_OK");
}

#[test]
fn malformed_json_unclosed_strings_arrays_objects_and_trailing_garbage() {
    let out = build_and_run(
        "malformed_json_struct",
        r#"module MalformedJsonStruct

import std.data.json

def main -> Int64
  assert json.parse("").err?
  assert json.parse("   ").err?
  assert json.parse("\"unclosed string").err?
  assert json.parse("[1, 2, 3").err?
  assert json.parse("{\"a\": 1").err?
  assert json.parse("{\"a\": 1,}").err?
  assert json.parse("[1, 2,]").err?
  assert json.parse("{\"a\" 1}").err?
  assert json.parse("{123: \"num_key\"}").err?
  assert json.parse("{\"a\": 1} trailing").err?
  assert json.parse("true false").err?
  assert !json.valid?("{\"x\": [1, 2}")

  puts "MALFORMED_JSON_STRUCT_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_JSON_STRUCT_OK");
}

#[test]
fn malformed_json_bad_escapes_invalid_numbers_nan_inf() {
    let out = build_and_run(
        "malformed_json_num_esc",
        r#"module MalformedJsonNumEsc

import std.data.json

def main -> Int64
  # Invalid numbers (RFC 8259 forbids leading zeros, NaN, Infinity, bare sign/dot)
  assert json.parse("01").err?
  assert json.parse("-").err?
  assert json.parse("1.").err?
  assert json.parse(".5").err?
  assert json.parse("1e").err?
  assert json.parse("1e+").err?
  assert json.parse("NaN").err?
  assert json.parse("Infinity").err?
  assert json.parse("-Infinity").err?

  # Invalid escapes
  assert json.parse("\"\\q\"").err?
  assert json.parse("\"\\u12\"").err?
  assert json.parse("\"\\uZZZZ\"").err?
  assert json.parse("\"raw\nnewline\"").err?

  puts "MALFORMED_JSON_NUM_ESC_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_JSON_NUM_ESC_OK");
}

#[test]
fn malformed_json_deep_nesting_and_empty_inputs() {
    let out = build_and_run(
        "malformed_json_depth",
        r#"module MalformedJsonDepth

import std.data.json

def main -> Int64
  # 300-deep nested arrays (either rejected by depth guard or parsed cleanly — never crash!)
  mut sb = String.new
  i = 0
  while i < 300
    sb.push!("[")
    i += 1
  end
  sb.push!("1")
  i = 0
  while i < 300
    sb.push!("]")
    i += 1
  end
  res = json.parse(sb.as_str)
  # Check unclosed 300-deep MUST return Err
  mut sb2 = String.new
  i = 0
  while i < 300
    sb2.push!("[")
    i += 1
  end
  assert json.parse(sb2.as_str).err?

  # Valid moderate depth (20) must succeed
  mut sb3 = String.new
  i = 0
  while i < 20
    sb3.push!("[")
    i += 1
  end
  sb3.push!("42")
  i = 0
  while i < 20
    sb3.push!("]")
    i += 1
  end
  assert json.parse(sb3.as_str).ok?
  _ = res.ok?

  puts "MALFORMED_JSON_DEPTH_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_JSON_DEPTH_OK");
}

#[test]
fn malformed_toml_unclosed_quotes_bad_tables_and_invalid_values() {
    let out = build_and_run(
        "malformed_toml",
        r#"module MalformedToml

import std.data.toml

def main -> Int64
  assert toml.parse("key = \"unclosed").err?
  assert toml.parse("[unclosed_table").err?
  assert toml.parse("[]\na = 1").err?
  assert toml.parse("= \"missing_key\"").err?
  assert toml.parse("a = [1, 2").err?
  assert toml.parse("a = ").err?
  assert toml.parse("bad line without equals").err?

  puts "MALFORMED_TOML_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_TOML_OK");
}

#[test]
fn malformed_yaml_bad_indentation_unclosed_flow_and_invalid_docs() {
    let out = build_and_run(
        "malformed_yaml",
        r#"module MalformedYaml

import std.data.yaml

def main -> Int64
  assert yaml.parse("a: \"unclosed").err?
  assert yaml.parse("a: [1, 2").err?
  assert yaml.parse("a: {k: 1").err?
  assert yaml.parse("a: 'unclosed single").err?
  # Missing key / broken colon structures must not crash
  _ = yaml.parse(":::\n  - [[\n")

  puts "MALFORMED_YAML_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_YAML_OK");
}

#[test]
fn malformed_csv_unclosed_quotes_and_stray_quotes() {
    let out = build_and_run(
        "malformed_csv",
        r#"module MalformedCsv

import std.data.csv

def main -> Int64
  assert csv.parse_rows("a,b\n1,\"unclosed").err?
  assert csv.parse_rows("a,b\n\"bad\"extra,2").err?
  # Empty input returns empty rows cleanly
  empty_rows = csv.parse_rows("") or return 1
  assert empty_rows.empty?

  puts "MALFORMED_CSV_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_CSV_OK");
}

#[test]
fn malformed_envfile_invalid_syntax_missing_equals_and_unclosed_quotes() {
    let out = build_and_run(
        "malformed_envfile",
        r#"module MalformedEnvfile

import std.data.envfile

def main -> Int64
  assert envfile.dotenv_parse("NO_EQUALS_LINE").err?
  assert envfile.dotenv_parse("KEY=\"unclosed quote").err?
  assert envfile.dotenv_parse("=value_without_key").err?
  assert envfile.dotenv_get_i64("PORT=not_a_number\n", "PORT").none?
  assert envfile.ini_get("[sec]\nk=1\n", "missing_sec", "k").none?

  puts "MALFORMED_ENVFILE_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_ENVFILE_OK");
}

#[test]
fn malformed_sqlite_syntax_error_missing_table_and_bind_oob() {
    let out = build_and_run(
        "malformed_sqlite_syntax",
        r#"module MalformedSqliteSyntax

import std.data.sqlite

def main -> Int64
  db = SqliteDb.open_memory or return 1

  # Invalid SQL syntax
  assert db.exec!("SELEKT * FORM nowhere").err?
  # Missing table
  assert db.query_sql!("SELECT * FROM does_not_exist").err?
  # Invalid prepare
  assert db.prepare("INSERT INTO ghost VALUES (?)").err?

  # Valid table + out-of-bounds parameter index bind error
  assert db.exec!("CREATE TABLE t (id INTEGER)").ok?
  stmt = db.prepare("INSERT INTO t (id) VALUES (?)") or return 1
  assert stmt.bind_int!(0, 1).err?
  assert stmt.bind_int!(99, 1).err?
  assert stmt.bind_named_int!(":nonexistent", 1).err?
  stmt.close!

  # SqlQuery placeholder mismatch validation
  q = SqlQuery.of("INSERT INTO t (id) VALUES (?)")
  assert sqlite.validate_query(q).err?
  db.close!

  puts "MALFORMED_SQLITE_SYNTAX_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_SQLITE_SYNTAX_OK");
}

#[test]
fn malformed_sqlite_unique_constraint_check_violation_and_readonly_write() {
    let dir = TempDirGuard::new("malformed_sqlite_constraints");
    let db_path = dir.path().join("ro_test.db");
    let db_str = db_path.to_str().unwrap();
    let src = format!(
        r#"module MalformedSqliteConstraints

import std.data.sqlite

def main -> Int64
  db = SqliteDb.open("{db_str}") or return 1
  assert db.exec!("CREATE TABLE users (id INTEGER PRIMARY KEY, email TEXT UNIQUE NOT NULL, age INTEGER CHECK(age >= 0))").ok?
  assert db.exec!("INSERT INTO users (id, email, age) VALUES (1, 'a@b.c', 25)").ok?

  # UNIQUE violation
  assert db.exec!("INSERT INTO users (id, email, age) VALUES (2, 'a@b.c', 30)").err?
  # NOT NULL violation
  assert db.exec!("INSERT INTO users (id, email, age) VALUES (3, NULL, 30)").err?
  # CHECK constraint violation
  assert db.exec!("INSERT INTO users (id, email, age) VALUES (4, 'd@e.f', -5)").err?
  db.close!

  # Open read-only and verify writes fail cleanly
  ro = SqliteDb.open_readonly("{db_str}") or return 1
  assert ro.exec!("INSERT INTO users (id, email, age) VALUES (5, 'ro@x.y', 10)").err?
  rows = ro.query_sql!("SELECT COUNT(*) FROM users") or return 1
  assert (rows[0].get_int(0) ?? 0) == 1
  ro.close!

  puts "MALFORMED_SQLITE_CONSTRAINTS_OK"
  0
end
"#
    );
    let out = build_and_run("malformed_sqlite_constraints", &src);
    assert_eq!(out, "MALFORMED_SQLITE_CONSTRAINTS_OK");
}

#[test]
fn malformed_unicode_invalid_utf8_overlong_surrogates_and_truncated() {
    let out = build_and_run(
        "malformed_unicode",
        r#"module MalformedUnicode

import std.text.unicode

def make_bytes_str(bs: Array[UInt8]) -> String
  mut sb = String.new
  i = 0
  while i < bs.size.to_int
    sb.push_byte!(bs[i])
    i += 1
  end
  sb
end

def main -> Int64
  # 1. Lone continuation byte 0x80
  s1 = make_bytes_str([0x80_u8])
  assert !unicode.valid?(s1.as_str) && unicode.decode_at(s1.as_str, 0).none?

  # 2. Overlong 2-byte NUL (0xC0 0x80) and overlong '/' (0xC0 0xAF)
  s2 = make_bytes_str([0xC0_u8, 0x80_u8])
  s3 = make_bytes_str([0xC0_u8, 0xAF_u8])
  assert !unicode.valid?(s2.as_str) && !unicode.valid?(s3.as_str)

  # 3. Overlong 3-byte (0xE0 0x80 0xAF)
  s4 = make_bytes_str([0xE0_u8, 0x80_u8, 0xAF_u8])
  assert !unicode.valid?(s4.as_str)

  # 4. UTF-16 surrogate U+D800 encoded in UTF-8 (0xED 0xA0 0x80)
  s5 = make_bytes_str([0xED_u8, 0xA0_u8, 0x80_u8])
  assert !unicode.valid?(s5.as_str)

  # 5. Out-of-range > U+10FFFF (0xF4 0x90 0x80 0x80)
  s6 = make_bytes_str([0xF4_u8, 0x90_u8, 0x80_u8, 0x80_u8])
  assert !unicode.valid?(s6.as_str)

  # 6. Truncated 2-byte, 3-byte, and 4-byte sequences
  assert !unicode.valid?(make_bytes_str([0xC3_u8]).as_str)
  assert !unicode.valid?(make_bytes_str([0xE2_u8, 0x82_u8]).as_str)
  assert !unicode.valid?(make_bytes_str([0xF0_u8, 0x9F_u8, 0x98_u8]).as_str)

  # 7. Invalid codepoints rejected by encode_char
  assert unicode.encode_char(-1).err?
  assert unicode.encode_char(0xD800).err?
  assert unicode.encode_char(0xDFFF).err?
  assert unicode.encode_char(0x110000).err?

  puts "MALFORMED_UNICODE_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_UNICODE_OK");
}

#[test]
fn malformed_regex_invalid_patterns_classes_and_quantifiers() {
    let out = build_and_run(
        "malformed_regex",
        r#"module MalformedRegex

import std.text.regex

def main -> Int64
  assert Regex.compile("[unclosed").err?
  assert Regex.compile("(unclosed").err?
  assert Regex.compile("unmatched)").err?
  assert Regex.compile("trailing\\").err?
  assert Regex.compile("*leading_star").err?
  assert Regex.compile("+leading_plus").err?
  assert Regex.compile("?leading_q").err?
  assert Regex.compile("(a|").err?
  assert Regex.compile("[]").err?

  # Valid pattern against pathological input completes in linear time (Thompson NFA)
  re_fb = Regex.compile("a*a*a*a*b") or return 1
  re = Regex.compile("(a?){15}a{15}").unwrap_or(re_fb)
  assert !re.is_match?("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")

  puts "MALFORMED_REGEX_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_REGEX_OK");
}

#[test]
fn malformed_encoding_invalid_hex_base64_base64url_and_base32() {
    let out = build_and_run(
        "malformed_encoding",
        r#"module MalformedEncoding

import std.crypto.encoding

def main -> Int64
  # Hex
  assert encoding.hex_decode("abc").err?      # odd length
  assert encoding.hex_decode("zzzz").err?     # non-hex chars
  assert encoding.hex_decode("12 34").err?    # spaces

  # Base64 & strict
  assert encoding.base64_decode("!!!").err?
  assert encoding.base64_decode_strict("Zm9").err?       # bad length
  assert encoding.base64_decode_strict("Zh==").err?      # non-zero trailing pad bits
  assert encoding.base64_decode_strict("Zm9v===").err?   # excessive padding

  # Base64URL
  assert encoding.base64url_decode_strict("Zm+v").err?   # '+' forbidden in url-safe
  assert encoding.base64url_decode_strict("Zm/v").err?   # '/' forbidden in url-safe

  # Base32
  assert encoding.base32_decode_strict("1890").err?      # invalid Base32 digits
  assert encoding.base32_decode_strict("MZX").err?       # bad length

  puts "MALFORMED_ENCODING_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_ENCODING_OK");
}

#[test]
fn malformed_uuid_invalid_lengths_hyphens_and_hex_chars() {
    let out = build_and_run(
        "malformed_uuid",
        r#"module MalformedUuid

import std.crypto.uuid

def main -> Int64
  assert Uuid.parse("").err?
  assert Uuid.parse("too-short").err?
  assert Uuid.parse("886313e1-3b8a-5372-9b90-0c9aee199e5d-extra").err?
  assert Uuid.parse("886313e1_3b8a_5372_9b90_0c9aee199e5d").err?
  assert Uuid.parse("zzzzzzzz-3b8a-5372-9b90-0c9aee199e5d").err?
  assert Uuid.parse("886313e1-3b8a5372--9b90-0c9aee199e5d").err?

  puts "MALFORMED_UUID_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_UUID_OK");
}

#[test]
fn malformed_net_invalid_ipv4_ipv6_and_socket_addr() {
    let out = build_and_run(
        "malformed_net_ip",
        r#"module MalformedNetIp

import std.net

def main -> Int64
  # Invalid IPv4
  assert Ipv4Addr.parse("").err?
  assert Ipv4Addr.parse("256.0.0.1").err?
  assert Ipv4Addr.parse("1.2.3").err?
  assert Ipv4Addr.parse("1.2.3.4.5").err?
  assert Ipv4Addr.parse("1.2.a.4").err?
  assert Ipv4Addr.parse("-1.0.0.1").err?

  # Invalid IPv6
  assert Ipv6Addr.parse("").err?
  assert Ipv6Addr.parse("2001::db8::1").err?
  assert Ipv6Addr.parse("gggg::1").err?
  assert Ipv6Addr.parse("1:2:3:4:5:6:7:8:9").err?
  assert Ipv6Addr.parse("12345::1").err?

  # Invalid IpAddr & SocketAddr
  assert net.parse_ip("not_an_ip").err?
  assert SocketAddr.parse("127.0.0.1").err?
  assert SocketAddr.parse("127.0.0.1:99999").err?
  assert SocketAddr.parse("127.0.0.1:abc").err?
  assert !net.valid_port?(-1) && !net.valid_port?(65536)
  assert !net.valid_cidr_prefix?(-1) && !net.valid_cidr_prefix?(33)

  puts "MALFORMED_NET_IP_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_NET_IP_OK");
}

#[test]
fn malformed_net_invalid_url_and_bad_percent_encoding() {
    let out = build_and_run(
        "malformed_net_url",
        r#"module MalformedNetUrl

import std.net.url

def main -> Int64
  assert url.parse_strict("").err?
  assert url.parse_strict("no-scheme-here").err?
  assert url.parse_strict("123bad://host/path").err?
  assert url.parse_strict("http://host:notaport/x").err?
  assert !url.safe_scheme?("javascript:alert(1)")
  assert !url.safe_scheme?("data:text/html,hi")

  # Malformed percent-encoding
  assert url.decode("%").err?
  assert url.decode("%2").err?
  assert url.decode("%ZZ").err?
  assert url.form_decode("bad%G0val").err?

  puts "MALFORMED_NET_URL_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_NET_URL_OK");
}

#[test]
fn malformed_net_http_bad_request_response_chunked_and_multipart() {
    let out = build_and_run(
        "malformed_net_http",
        r#"module MalformedNetHttp

import std.net.http

def main -> Int64
  # Malformed requests & responses
  assert http.parse_request("").err?
  assert http.parse_request("GARBAGE_NO_SPACES\r\n\r\n").err?
  assert http.parse_response("").err?
  assert http.parse_response("NOT_HTTP\r\n\r\n").err?

  # CRLF header injection guard
  hdrs = HttpHeaders.new
  assert hdrs.set_checked!("X-Test", "ok\r\nEvil: injected").err?
  assert hdrs.set_checked!("Bad Header", "val").err?
  assert !http.header_safe?("abc\r\ndef")
  assert !http.request_target_safe?("/bad\r\npath")

  # Malformed chunked encoding
  assert http.chunked_decode("ZZZ\r\nhello\r\n0\r\n\r\n").err?
  assert http.chunked_decode("5\r\nhi").err?

  # Malformed multipart
  assert http.parse_multipart("text/plain", "body".as_bytes).err?
  assert http.parse_multipart("multipart/form-data; boundary=abc", "no boundary here".as_bytes).err?

  puts "MALFORMED_NET_HTTP_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_NET_HTTP_OK");
}

#[test]
fn malformed_net_ws_truncated_frames_and_invalid_dns_tls_records() {
    let out = build_and_run(
        "malformed_net_ws_dns_tls",
        r#"module MalformedNetWsDnsTls

import std.net.ws
import std.net.dns
import std.net.tls

def main -> Int64
  # Truncated WebSocket frames
  assert ws.decode_frame(Array[UInt8].new, 0).err?
  assert ws.decode_frame([0x81_u8], 0).err?
  # Claims 10 bytes payload, only 2 present
  assert ws.decode_frame([0x81_u8, 0x0A_u8, 65_u8, 66_u8], 0).err?
  # Masked flag set without 4-byte mask key
  assert ws.decode_frame([0x81_u8, 0x82_u8, 1_u8, 2_u8], 0).err?

  # Invalid DNS packets (short header, compression pointer loop!)
  assert dns.parse_header([0_u8, 1_u8, 2_u8]).err?
  # Pointer loop at offset 0 pointing to offset 0 (0xC0 0x00)
  loop_pkt = [0xC0_u8, 0x00_u8]
  assert dns.decode_name(loop_pkt, 0).err?

  # Truncated TLS record header (< 5 bytes) & oversized length (> MAX_CIPHERTEXT)
  assert tls.parse_record_header([22_u8, 3_u8, 3_u8], 0).err?
  assert tls.encode_record_header(22_u8, 0x0303_u16, 20000_u16).err?

  puts "MALFORMED_WS_DNS_TLS_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_WS_DNS_TLS_OK");
}

#[test]
fn malformed_crypto_chacha20_poly1305_wrong_key_nonce_tag_aad_and_ct() {
    let out = build_and_run(
        "malformed_chacha",
        r#"module MalformedChacha

import std.crypto

def main -> Int64
  key: FixedArray[UInt8, 32] = FixedArray.filled(0x11_u8)
  nonce: FixedArray[UInt8, 12] = FixedArray.filled(0x22_u8)
  aad = "aad-ctx".as_bytes
  pt = "secret-message-12345".as_bytes

  enc = crypto.chacha20_poly1305_encrypt(key, nonce, aad, pt)

  # 1. Wrong key
  bad_key = key
  bad_key[0] = bad_key[0] ^ 1_u8
  assert crypto.chacha20_poly1305_decrypt(bad_key, nonce, aad, enc.ciphertext.as_bytes, enc.tag).err?

  # 2. Wrong nonce
  bad_nonce = nonce
  bad_nonce[11] = bad_nonce[11] ^ 1_u8
  assert crypto.chacha20_poly1305_decrypt(key, bad_nonce, aad, enc.ciphertext.as_bytes, enc.tag).err?

  # 3. Tampered ciphertext bit
  bad_ct = enc.ciphertext
  bad_ct[3] = bad_ct[3] ^ 0x10_u8
  assert crypto.chacha20_poly1305_decrypt(key, nonce, aad, bad_ct.as_bytes, enc.tag).err?

  # 4. Tampered tag
  bad_tag = enc.tag
  bad_tag[7] = bad_tag[7] ^ 0x80_u8
  assert crypto.chacha20_poly1305_decrypt(key, nonce, aad, enc.ciphertext.as_bytes, bad_tag).err?

  # 5. Tampered AAD
  assert crypto.chacha20_poly1305_decrypt(key, nonce, "aad-evil".as_bytes, enc.ciphertext.as_bytes, enc.tag).err?

  puts "MALFORMED_CHACHA_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_CHACHA_OK");
}

#[test]
fn malformed_crypto_aes256_gcm_wrong_key_nonce_tag_aad_and_ct() {
    let out = build_and_run(
        "malformed_aesgcm",
        r#"module MalformedAesGcm

import std.crypto

def main -> Int64
  key: FixedArray[UInt8, 32] = FixedArray.filled(0x33_u8)
  nonce: FixedArray[UInt8, 12] = FixedArray.filled(0x44_u8)
  aad = "aes-aad".as_bytes
  pt = "confidential-aes-gcm-payload".as_bytes

  enc = crypto.aes256_gcm_encrypt(key, nonce, aad, pt)

  bad_key = key
  bad_key[31] = bad_key[31] ^ 1_u8
  assert crypto.aes256_gcm_decrypt(bad_key, nonce, aad, enc.ciphertext.as_bytes, enc.tag).err?

  bad_nonce = nonce
  bad_nonce[0] = bad_nonce[0] ^ 1_u8
  assert crypto.aes256_gcm_decrypt(key, bad_nonce, aad, enc.ciphertext.as_bytes, enc.tag).err?

  bad_ct = enc.ciphertext
  bad_ct[0] = bad_ct[0] ^ 1_u8
  assert crypto.aes256_gcm_decrypt(key, nonce, aad, bad_ct.as_bytes, enc.tag).err?

  bad_tag = enc.tag
  bad_tag[15] = bad_tag[15] ^ 1_u8
  assert crypto.aes256_gcm_decrypt(key, nonce, aad, enc.ciphertext.as_bytes, bad_tag).err?

  assert crypto.aes256_gcm_decrypt(key, nonce, "wrong-aad".as_bytes, enc.ciphertext.as_bytes, enc.tag).err?

  puts "MALFORMED_AESGCM_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_AESGCM_OK");
}

#[test]
fn malformed_crypto_ed25519_bad_sig_wrong_pubkey_and_x25519_low_order() {
    let out = build_and_run(
        "malformed_ed_x25519",
        r#"module MalformedEdX25519

import std.crypto

def main -> Int64
  seed1: FixedArray[UInt8, 32] = FixedArray.filled(0x55_u8)
  seed2: FixedArray[UInt8, 32] = FixedArray.filled(0x66_u8)
  pub1 = crypto.ed25519_public_key(seed1)
  pub2 = crypto.ed25519_public_key(seed2)
  msg = "authentic-doc".as_bytes
  sig = crypto.ed25519_sign(seed1, msg)
  assert crypto.ed25519_verify(pub1, msg, sig)

  # Wrong pubkey
  assert !crypto.ed25519_verify(pub2, msg, sig)
  # Tampered msg
  assert !crypto.ed25519_verify(pub1, "authentic-dod".as_bytes, sig)
  # Tampered sig
  bad_sig = sig
  bad_sig[32] = bad_sig[32] ^ 0x04_u8
  assert !crypto.ed25519_verify(pub1, msg, bad_sig)
  # All-zero sig
  zero_sig: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
  assert !crypto.ed25519_verify(pub1, msg, zero_sig)

  # X25519 low-order points (0 and 1) rejected
  p_zero: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  assert crypto.try_x25519(seed1, p_zero).err?
  p_one: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  p_one[0] = 1_u8
  assert crypto.try_x25519(seed1, p_one).err?

  puts "MALFORMED_ED_X25519_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_ED_X25519_OK");
}

#[test]
fn malformed_crypto_kdf_and_math_parse_errors() {
    let out = build_and_run(
        "malformed_kdf_math",
        r#"module MalformedKdfMath

import std.crypto
import std.math.bigint
import std.math.decimal
import std.os.time

def main -> Int64
  # HKDF-SHA256 invalid lengths (<= 0 or > 255*32 = 8160)
  assert crypto.try_hkdf_sha256("s".as_bytes, "k".as_bytes, "i".as_bytes, 0).err?
  assert crypto.try_hkdf_sha256("s".as_bytes, "k".as_bytes, "i".as_bytes, -5).err?
  assert crypto.try_hkdf_sha256("s".as_bytes, "k".as_bytes, "i".as_bytes, 9000).err?

  # PBKDF2 invalid iterations / dk_len
  assert crypto.try_pbkdf2_sha256("p".as_bytes, "s".as_bytes, 0, 32).err?
  assert crypto.try_pbkdf2_sha256("p".as_bytes, "s".as_bytes, 1, 0).err?

  # BigInt & Decimal malformed strings & div by zero
  assert BigInt.parse("").err?
  assert BigInt.parse("123abc").err?
  assert BigInt.from_i64(10).div_rem(BigInt.zero).err?
  assert Decimal.parse("").err?
  assert Decimal.parse("1.2.3").err?
  assert Decimal.parse("abc").err?
  assert Decimal.from_int(5).div(Decimal.zero, 2).err?

  # DateTime invalid dates (Feb 29 on non-leap year, month 13, garbage)
  assert DateTime.parse_iso8601("2025-02-29T00:00:00Z").err?
  assert DateTime.parse_iso8601("2026-13-01T00:00:00Z").err?
  assert DateTime.parse_iso8601("not-a-date").err?

  puts "MALFORMED_KDF_MATH_OK"
  0
end
"#,
    );
    assert_eq!(out, "MALFORMED_KDF_MATH_OK");
}

// ============================================================================
// Section 2: OS / IO / FD / Net Error Paths & Large Buffers (16 tests)
// ============================================================================

#[test]
fn os_io_fs_nonexistent_read_stat_remove_and_rename() {
    let dir = TempDirGuard::new("os_fs_notfound");
    let missing = dir.path().join("definitely_missing.txt");
    let dst = dir.path().join("dst.txt");
    let src = format!(
        r#"module OsFsNotFound

import std.io.fs

def main -> Int64
  m = "{missing}"
  d = "{dst}"
  assert !fs.exists?(m)
  r1 = fs.read_string(m)
  assert r1.err?
  assert fs.read_bytes(m).err?
  assert fs.stat(m).err?
  assert fs.remove_file(m).err?
  assert fs.rename(m, d).err?
  assert fs.read_dir(m).err?
  assert File.open(m).err?

  puts "FS_NOTFOUND_OK"
  0
end
"#,
        missing = missing.to_str().unwrap(),
        dst = dst.to_str().unwrap(),
    );
    let out = build_and_run("os_fs_notfound", &src);
    assert_eq!(out, "FS_NOTFOUND_OK");
}

#[test]
fn os_io_fs_open_dir_as_file_and_missing_parent_dir() {
    let dir = TempDirGuard::new("os_fs_edge_errs");
    let dir_str = dir.path().to_str().unwrap();
    let src = format!(
        r#"module OsFsEdgeErrs

import std.io.fs
import std.io.path

def main -> Int64
  root = "{dir_str}"
  # Write into nonexistent parent dir fails
  bad_file = path.join3(root, "no_such_parent", "file.txt")
  assert fs.write_string(bad_file.as_str, "x").err?

  # create_new on existing file returns Err
  existing = path.join(root, "exists.txt")
  assert fs.write_string(existing.as_str, "v1").ok?
  assert File.open_options(existing.as_str, OpenOptions.new.write(true).create_new(true)).err?

  # rmdir on non-empty directory fails
  sub = path.join(root, "nonempty")
  assert fs.mkdir(sub.as_str, 493_i32).ok?
  assert fs.write_string(path.join(sub.as_str, "inside.txt").as_str, "hi").ok?
  assert fs.rmdir(sub.as_str).err?

  # Opening a directory for write fails
  assert File.create(sub.as_str).err?

  puts "FS_EDGE_ERRS_OK"
  0
end
"#
    );
    let out = build_and_run("os_fs_edge_errs", &src);
    assert_eq!(out, "FS_EDGE_ERRS_OK");
}

#[test]
fn os_io_fs_seek_negative_and_cursor_eof_bounds() {
    let dir = TempDirGuard::new("os_fs_seek_eof");
    let file_path = dir.path().join("short.txt");
    let src = format!(
        r#"module OsFsSeekEof

import std.io
import std.io.fs
import std.io.bytes

def main -> Int64
  p = "{file_path}"
  assert fs.write_string(p, "abcde").ok?
  f = File.open(p) or return 1
  assert f.seek!(SeekFrom::Start(-10)).err?
  assert f.close!.ok?

  # Cursor EOF & negative seek
  cur = Cursor.from_str("hello")
  assert cur.seek!(SeekFrom::Start(-1)).err?
  assert io.read_exact!(mut cur, 100).err?

  # ByteBuf read past EOF returns Err
  bb = ByteBuf.from_str("ab")
  assert bb.read_u8!.ok?
  assert bb.read_be_u32!.err?

  puts "SEEK_EOF_OK"
  0
end
"#,
        file_path = file_path.to_str().unwrap(),
    );
    let out = build_and_run("os_fs_seek_eof", &src);
    assert_eq!(out, "SEEK_EOF_OK");
}

#[test]
fn os_io_fs_fd_table_churn_250_open_read_close_cycles() {
    let dir = TempDirGuard::new("os_fs_fd_churn");
    let dir_str = dir.path().to_str().unwrap();
    let src = format!(
        r#"module OsFsFdChurn

import std.io.fs
import std.io.path

def main -> Int64
  root = "{dir_str}"
  target = path.join(root, "churn.txt")
  i = 0
  total_bytes = 0
  while i < 250
    msg = "cycle-#{{i}}"
    assert fs.write_string(target.as_str, msg.as_str).ok?
    got = fs.read_string(target.as_str) or return 1
    assert got == msg
    total_bytes += got.size.to_int
    i += 1
  end
  assert fs.remove_file(target.as_str).ok?

  puts "FD_CHURN_OK:#{{i}}:#{{total_bytes}}"
  0
end
"#
    );
    let out = build_and_run("os_fs_fd_churn", &src);
    assert!(out.starts_with("FD_CHURN_OK:250:"), "got {out}");
}

#[test]
fn os_io_fs_temp_file_and_temp_dir_raii_stress_100_cycles() {
    let out = build_and_run(
        "os_fs_temp_raii_churn",
        r#"module OsFsTempRaiiChurn

import std.io.fs

def main -> Int64
  i = 0
  while i < 100
    tf_p = ""
    if true
      tf = TempFile.create("dm_churn_f_") or return 1
      tf_p = tf.file_path.to_string
      assert tf.write_str!("data").ok?
    end
    assert !fs.exists?(tf_p.as_str)
    i += 1
  end

  j = 0
  while j < 50
    td_p = ""
    if true
      td = TempDir.create("dm_churn_d_") or return 1
      td_p = td.dir_path.to_string
      assert fs.write_string(td.child_path("k.txt").as_str, "v").ok?
    end
    assert !fs.exists?(td_p.as_str)
    j += 1
  end

  puts "TEMP_RAII_CHURN_OK:#{i}:#{j}"
  0
end
"#,
    );
    assert_eq!(out, "TEMP_RAII_CHURN_OK:100:50");
}

#[test]
fn os_sys_pipe_closed_write_and_nonblocking_would_block() {
    let out = build_and_run(
        "os_sys_pipe_err",
        r#"module OsSysPipeErr

import std.os.sys

def main -> Int64
  p = Pipe.create or return 1
  assert p.set_nonblocking!(true).ok?
  # Non-blocking read on empty pipe returns Err (EAGAIN/WouldBlock)
  assert p.read_string!(16).err?

  # Write, close writer, read payload, then read EOF (empty string)
  assert p.write_str!("ok").unwrap_or(-1) == 2
  assert p.close_write!.ok?
  assert p.read_string!(16).unwrap_or("") == "ok"
  eof_s = p.read_string!(16) or return 1
  assert eof_s.empty?
  p.close!

  # Zero-length mmap rejected
  assert Mmap.anon_rw(0).err?

  puts "SYS_PIPE_ERR_OK"
  0
end
"#,
    );
    assert_eq!(out, "SYS_PIPE_ERR_OK");
}

#[test]
fn os_process_nonexistent_binary_and_nonzero_exit_codes() {
    let out = build_and_run(
        "os_proc_errs",
        r#"module OsProcErrs

import std.os.process

def main -> Int64
  # Non-existent binary fails cleanly
  r_bad = Command.new("/nonexistent_demantoid_bin_xyz_999").output!
  assert r_bad.err?

  # Non-zero exit code + separate stdout/stderr capture
  c = Command.new("sh")
  c.arg!("-c")
  c.arg!("echo out_line; echo err_line >&2; exit 42")
  res = c.output! or return 1
  assert !res.success? && res.exit_code == 42_i32
  assert res.stdout.as_str.trim == "out_line"
  assert res.stderr.as_str.trim == "err_line"

  puts "PROC_ERRS_OK:#{res.exit_code}"
  0
end
"#,
    );
    assert_eq!(out, "PROC_ERRS_OK:42");
}

#[test]
fn os_process_empty_output_and_large_stdout_over_128kb() {
    let out = build_and_run(
        "os_proc_large_stdout",
        r#"module OsProcLargeStdout

import std.os.process

def main -> Int64
  # Empty stdout
  r_empty = Command.new("true").output! or return 1
  assert r_empty.ok? && r_empty.stdout.empty? && r_empty.stderr.empty?

  # Generate >128KB (131,072 bytes) on stdout to exceed Linux 64KB pipe buffer
  c = Command.new("sh")
  c.arg!("-c")
  c.arg!("dd if=/dev/zero bs=1024 count=130 2>/dev/null | tr '\\0' 'A'")
  r_big = c.output! or return 1
  assert r_big.ok?
  assert r_big.stdout.size.to_int == 133120
  assert r_big.stdout.as_str.byte_at(0) == 65_u8
  assert r_big.stdout.as_str.byte_at(133119) == 65_u8

  puts "PROC_LARGE_OK:#{r_big.stdout.size}"
  0
end
"#,
    );
    assert_eq!(out, "PROC_LARGE_OK:133120");
}

#[test]
fn os_process_stdin_large_roundtrip_over_64kb_via_cat() {
    let out = build_and_run(
        "os_proc_large_stdin",
        r#"module OsProcLargeStdin

import std.os.process
import std.crypto

def main -> Int64
  # Build 72KB payload (> 64KB pipe buffer) and pipe through `cat`
  mut sb = String.new
  i = 0
  while i < 1152
    sb.push!("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
    i += 1
  end
  payload = sb
  assert payload.size.to_int == 73728

  c = Command.new("cat")
  c.stdin_str!(payload.as_str)
  res = c.output! or return 1
  assert res.ok?
  assert res.stdout.size == payload.size
  assert crypto.sha256_hex(res.stdout.as_bytes) == crypto.sha256_hex(payload.as_bytes)

  puts "PROC_STDIN_LARGE_OK:#{res.stdout.size}"
  0
end
"#,
    );
    assert_eq!(out, "PROC_STDIN_LARGE_OK:73728");
}

#[test]
fn os_cli_missing_required_pos_unknown_flags_and_bad_int_opt() {
    let out = build_and_run(
        "os_cli_errs",
        r#"module OsCliErrs

import std.os.cli

def main -> Int64
  spec = CliSpec.new("tool", "0.1", "test")
  spec.flag!("verbose", "v", "Verbose")
  spec.opt!("port", "p", "8080", "", "Port")
  spec.pos!("file", true, "Required file")

  # Missing required positional
  assert spec.parse(["-v".to_string]).err?
  # Unknown flag
  assert spec.parse(["--unknown-flag".to_string, "a.dm".to_string]).err?
  # Option missing its value
  assert spec.parse(["--port".to_string]).err?
  # Non-integer value for get_opt_i64
  ok_parsed = spec.parse(["--port".to_string, "not_int".to_string, "a.dm".to_string]) or return 1
  assert ok_parsed.get_opt_i64("port").err?

  puts "CLI_ERRS_OK"
  0
end
"#,
    );
    assert_eq!(out, "CLI_ERRS_OK");
}

#[test]
fn net_tcp_connect_closed_port_returns_err() {
    let out = build_and_run(
        "net_tcp_closed",
        r#"module NetTcpClosed

import std.net

def main -> Int64
  # Bind ephemeral port 0, capture port, close immediately so port is closed
  l = TcpListener.bind("127.0.0.1", 0) or return 1
  closed_port = l.local_port or return 1
  l.close!

  res = TcpStream.connect_timeout("127.0.0.1", closed_port, 500)
  assert res.err?

  puts "TCP_CLOSED_OK"
  0
end
"#,
    );
    assert_eq!(out, "TCP_CLOSED_OK");
}

#[test]
fn net_tcp_peer_early_close_and_partial_read_handling() {
    let out = build_and_run(
        "net_tcp_early_close",
        r#"module NetTcpEarlyClose

import std.net

def client_expect_eof(port: Int64) -> Bool
  s = TcpStream.connect("127.0.0.1", port) or return false
  _ = s.set_timeouts!(2000, 2000)
  # Server only sends 5 bytes then closes; requesting 100 exact bytes must return Err
  r = s.read_exact!(100)
  s.close!
  r.err?
end

def main -> Int64
  l = TcpListener.bind("127.0.0.1", 0) or return 1
  port = l.local_port or return 1
  got_err = task_scope do |s|
    cli = s.spawn { client_expect_eof(port) }
    match l.accept!
    when Ok(pair)
      conn, _peer = pair
      assert conn.write_all_str!("short").ok?
      conn.close!
    when Err(_)
      assert false
    end
    cli.join
  end
  l.close!
  assert got_err

  puts "TCP_EARLY_CLOSE_OK"
  0
end
"#,
    );
    assert_eq!(out, "TCP_EARLY_CLOSE_OK");
}

#[test]
fn net_tcp_large_loopback_transfer_256kb_byte_integrity() {
    let out = build_and_run(
        "net_tcp_large_256k",
        r#"module NetTcpLarge256k

import std.net
import std.crypto

def make_payload_256k -> String
  mut sb = String.new
  i = 0
  while i < 4096
    sb.push!("0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz-_")
    i += 1
  end
  sb
end

def client_send_and_hash(port: Int64) -> String
  data = make_payload_256k
  s = TcpStream.connect("127.0.0.1", port) or return ""
  _ = s.set_timeouts!(5000, 5000)
  assert s.write_all!(data.as_bytes).ok?
  _ = s.shutdown!(SHUTDOWN_WRITE)
  reply = s.read_all_str! or return ""
  s.close!
  reply
end

def main -> Int64
  expected_hash = crypto.sha256_hex(make_payload_256k.as_bytes)
  l = TcpListener.bind("127.0.0.1", 0) or return 1
  port = l.local_port or return 1

  got_hash = task_scope do |s|
    cli = s.spawn { client_send_and_hash(port) }
    match l.accept!
    when Ok(pair)
      conn, _peer = pair
      _ = conn.set_timeouts!(5000, 5000)
      match conn.read_all!
      when Ok(received)
        assert received.size.to_int == 262144
        h = crypto.sha256_hex(received.as_bytes)
        assert conn.write_all_str!(h.as_str).ok?
        _ = conn.shutdown!(SHUTDOWN_WRITE)
      when Err(_)
        assert false
      end
      conn.close!
    when Err(_)
      assert false
    end
    cli.join
  end
  l.close!
  assert got_hash == expected_hash

  puts "TCP_256K_OK:#{got_hash}"
  0
end
"#,
    );
    assert!(out.starts_with("TCP_256K_OK:"), "got {out}");
    assert_eq!(out.len(), "TCP_256K_OK:".len() + 64);
}

#[test]
fn net_udp_nonblocking_empty_recv_and_burst_loopback() {
    let out = build_and_run(
        "net_udp_stress",
        r#"module NetUdpStress

import std.net
import std.io.bytes

def main -> Int64
  srv = UdpSocket.bind("127.0.0.1", 0) or return 1
  srv_port = srv.local_port or return 1
  assert srv.set_nonblocking!(true).ok?
  # Non-blocking recv on empty UDP socket returns Err
  assert srv.recv_from!(64).err?

  # Switch back to blocking with timeout and exchange 50 datagrams
  assert srv.set_nonblocking!(false).ok?
  _ = srv.set_timeouts!(3000, 3000)

  cli = UdpSocket.bind("127.0.0.1", 0) or return 1
  _ = cli.set_timeouts!(3000, 3000)

  i = 0
  while i < 50
    msg = "dgram-#{i}"
    assert cli.send_to!(msg.as_bytes, "127.0.0.1", srv_port).unwrap_or(-1) == msg.size.to_int
    got_pair = srv.recv_from!(64) or return 1
    got, _from = got_pair
    assert bytes.to_string(got.as_bytes) == msg
    i += 1
  end
  cli.close!
  srv.close!

  puts "UDP_BURST_OK:#{i}"
  0
end
"#,
    );
    assert_eq!(out, "UDP_BURST_OK:50");
}

#[test]
fn net_http_loopback_404_and_large_chunked_response() {
    let out = build_and_run(
        "net_http_stress",
        r#"module NetHttpStress

import std.net.http

def make_64k_body -> String
  mut sb = String.new
  i = 0
  while i < 1024
    sb.push!("HTTP_CHUNKED_BODY_PAYLOAD_0123456789_ABCDEFGHIJKLMNOPQRSTUVWXYZ!")
    i += 1
  end
  sb
end

def run_clients(port: Int64) -> (Int64, Int64, Int64)
  c1 = HttpConnection.connect("127.0.0.1", port, 3000) or return (-1, -1, -1)
  r1 = c1.get!("/does-not-exist") or return (-1, -1, -1)
  st1 = r1.status
  c1.close!

  c2 = HttpConnection.connect("127.0.0.1", port, 3000) or return (-1, -1, -1)
  r2 = c2.get!("/big") or return (-1, -1, -1)
  st2 = r2.status
  len2 = r2.body_str.size.to_int
  c2.close!
  (st1, st2, len2)
end

def main -> Int64
  router = HttpRouter.new
  router.get!("/big") do |_r|
    body = make_64k_body
    HttpResponse.chunked(200, "text/plain", body.as_bytes)
  end

  srv = HttpServer.bind("127.0.0.1", 0) or return 1
  port = srv.local_port or return 1
  srv.set_timeout!(4000)

  st1, st2, len2 = task_scope do |s|
    cli = s.spawn { run_clients(port) }
    assert srv.serve_n!(router, 2).unwrap_or(-1) == 2
    cli.join
  end
  srv.close!
  assert st1 == 404 && st2 == 200 && len2 == 65536

  puts "HTTP_STRESS_OK:#{st1}:#{st2}:#{len2}"
  0
end
"#,
    );
    assert_eq!(out, "HTTP_STRESS_OK:404:200:65536");
}

#[test]
fn net_unix_socket_missing_path_returns_err() {
    let dir = TempDirGuard::new("net_unix_missing");
    let missing = dir.path().join("no_such.sock");
    let src = format!(
        r#"module NetUnixMissing

import std.net

def main -> Int64
  assert UnixStream.connect("{missing}").err?
  puts "UNIX_MISSING_OK"
  0
end
"#,
        missing = missing.to_str().unwrap(),
    );
    let out = build_and_run("net_unix_missing", &src);
    assert_eq!(out, "UNIX_MISSING_OK");
}

// ============================================================================
// Section 3: High-Contention Multithreaded Concurrency & Memory Stress (30 tests)
// ============================================================================

#[test]
fn stress_channel_bounded_4p_4c_4000_items_exact_sum() {
    let out = build_and_run(
        "stress_chan_4p4c",
        r#"module StressChan4p4c

import std.sync.channel

def produce_range(ch: Channel[Int64], start: Int64, count: Int64) -> Int64
  i = 0
  while i < count
    assert ch.send!(start + i).ok?
    i += 1
  end
  count
end

def consume_all(ch: Channel[Int64]) -> (Int64, Int64)
  cnt = 0
  acc = 0
  while true
    v = ch.recv! or break
    acc += v
    cnt += 1
  end
  (cnt, acc)
end

def main -> Int64
  ch = Channel[Int64].bounded(16)
  total_cnt, total_sum = task_scope do |s|
    p1 = s.spawn { produce_range(ch, 1, 1000) }
    p2 = s.spawn { produce_range(ch, 1001, 1000) }
    p3 = s.spawn { produce_range(ch, 2001, 1000) }
    p4 = s.spawn { produce_range(ch, 3001, 1000) }

    c1 = s.spawn { consume_all(ch) }
    c2 = s.spawn { consume_all(ch) }
    c3 = s.spawn { consume_all(ch) }
    c4 = s.spawn { consume_all(ch) }

    _ = p1.join + p2.join + p3.join + p4.join
    ch.close!

    n1, s1 = c1.join
    n2, s2 = c2.join
    n3, s3 = c3.join
    n4, s4 = c4.join
    (n1 + n2 + n3 + n4, s1 + s2 + s3 + s4)
  end
  # sum(1..=4000) = 4000 * 4001 / 2 = 8002000
  assert total_cnt == 4000
  assert total_sum == 8002000

  puts "CHAN_4P4C_OK:#{total_cnt}:#{total_sum}"
  0
end
"#,
    );
    assert_eq!(out, "CHAN_4P4C_OK:4000:8002000");
}

#[test]
fn stress_channel_unbounded_6p_2c_3000_items_exact_sum() {
    let out = build_and_run(
        "stress_chan_6p2c",
        r#"module StressChan6p2c

import std.sync.channel

def main -> Int64
  ch = Channel[Int64].unbounded
  cnt, sum = task_scope do |s|
    p1 = s.spawn do
      i = 1
      while i <= 500
        assert ch.send!(i).ok?
        i += 1
      end
      0
    end
    p2 = s.spawn do
      i = 1
      while i <= 500
        assert ch.send!(i).ok?
        i += 1
      end
      0
    end
    p3 = s.spawn do
      i = 1
      while i <= 500
        assert ch.send!(i).ok?
        i += 1
      end
      0
    end
    p4 = s.spawn do
      i = 1
      while i <= 500
        assert ch.send!(i).ok?
        i += 1
      end
      0
    end
    p5 = s.spawn do
      i = 1
      while i <= 500
        assert ch.send!(i).ok?
        i += 1
      end
      0
    end
    p6 = s.spawn do
      i = 1
      while i <= 500
        assert ch.send!(i).ok?
        i += 1
      end
      0
    end

    c1 = s.spawn do
      c = 0
      a = 0
      while true
        v = ch.recv! or break
        a += v
        c += 1
      end
      (c, a)
    end
    c2 = s.spawn do
      c = 0
      a = 0
      while true
        v = ch.recv! or break
        a += v
        c += 1
      end
      (c, a)
    end

    _ = p1.join + p2.join + p3.join + p4.join + p5.join + p6.join
    ch.close!
    n1, s1 = c1.join
    n2, s2 = c2.join
    (n1 + n2, s1 + s2)
  end
  # 6 * sum(1..=500) = 6 * 125250 = 751500
  assert cnt == 3000 && sum == 751500

  puts "CHAN_6P2C_OK:#{cnt}:#{sum}"
  0
end
"#,
    );
    assert_eq!(out, "CHAN_6P2C_OK:3000:751500");
}

#[test]
fn stress_channel_string_4p_4c_heap_ownership_transfer() {
    let out = build_and_run(
        "stress_chan_string",
        r#"module StressChanString

import std.sync.channel

def send_strings(ch: Channel[String], worker_id: Int64, count: Int64) -> Int64
  i = 0
  while i < count
    # Heap-allocated (> SSO) string transferred via `take` across OS threads
    msg = "worker_#{worker_id}_heap_payload_message_number_#{i}_end"
    assert ch.send!(take msg).ok?
    i += 1
  end
  count
end

def recv_strings(ch: Channel[String]) -> (Int64, Int64)
  cnt = 0
  total_len = 0
  while true
    s = ch.recv! or break
    assert s.size > 24_u64
    total_len += s.size.to_int
    cnt += 1
  end
  (cnt, total_len)
end

def main -> Int64
  ch = Channel[String].bounded(16)
  cnt, bytes = task_scope do |s|
    p1 = s.spawn { send_strings(ch, 1, 300) }
    p2 = s.spawn { send_strings(ch, 2, 300) }
    p3 = s.spawn { send_strings(ch, 3, 300) }
    p4 = s.spawn { send_strings(ch, 4, 300) }

    c1 = s.spawn { recv_strings(ch) }
    c2 = s.spawn { recv_strings(ch) }
    c3 = s.spawn { recv_strings(ch) }
    c4 = s.spawn { recv_strings(ch) }

    _ = p1.join + p2.join + p3.join + p4.join
    ch.close!

    n1, b1 = c1.join
    n2, b2 = c2.join
    n3, b3 = c3.join
    n4, b4 = c4.join
    (n1 + n2 + n3 + n4, b1 + b2 + b3 + b4)
  end
  assert cnt == 1200 && bytes > 40000

  puts "CHAN_STRING_OK:#{cnt}"
  0
end
"#,
    );
    assert_eq!(out, "CHAN_STRING_OK:1200");
}

#[test]
fn stress_channel_i64_and_str_closed_send_and_try_ops() {
    let out = build_and_run(
        "stress_chan_try_close",
        r#"module StressChanTryClose

import std.sync.channel

def main -> Int64
  # ChannelI64 try_send full & try_recv empty & closed send Err
  ci = ChannelI64.bounded(2)
  assert ci.try_recv!.none?
  assert ci.try_send!(10).unwrap_or(false)
  assert ci.try_send!(20).unwrap_or(false)
  assert !ci.try_send!(30).unwrap_or(true) # full -> Ok(false)
  assert ci.size == 2
  assert (ci.try_recv! ?? -1) == 10
  ci.close!
  assert ci.closed?
  assert ci.send!(99).err?
  assert (ci.recv! ?? -1) == 20 # buffered item still drained after close!
  assert ci.recv!.none?

  # ChannelStr bounded + multi-thread drain
  cs = ChannelStr.bounded(4)
  cnt = task_scope do |s|
    p = s.spawn do
      i = 0
      while i < 200
        assert cs.send!("msg-#{i}".as_str).ok?
        i += 1
      end
      cs.close!
      0
    end
    c = s.spawn do
      n = 0
      while true
        v = cs.recv!
        break if v.none?
        n += 1
      end
      n
    end
    _ = p.join
    c.join
  end
  assert cnt == 200 && cs.send!("after-close").err?

  puts "CHAN_TRY_CLOSE_OK:#{cnt}"
  0
end
"#,
    );
    assert_eq!(out, "CHAN_TRY_CLOSE_OK:200");
}

#[test]
fn stress_channel_ping_pong_two_way_1000_rounds() {
    let out = build_and_run(
        "stress_chan_pingpong",
        r#"module StressChanPingPong

import std.sync.channel

def main -> Int64
  ping = Channel[Int64].bounded(1)
  pong = Channel[Int64].bounded(1)

  final_val = task_scope do |s|
    worker = s.spawn do
      while true
        v = ping.recv! or break
        assert pong.send!(v + 1).ok?
      end
      0
    end

    cur = 0
    i = 0
    while i < 1000
      assert ping.send!(cur).ok?
      cur = pong.recv! ?? -1
      i += 1
    end
    ping.close!
    _ = worker.join
    cur
  end
  assert final_val == 1000

  puts "PING_PONG_OK:#{final_val}"
  0
end
"#,
    );
    assert_eq!(out, "PING_PONG_OK:1000");
}

#[test]
fn stress_spsc_ring_15000_items_wraparound_exact_order() {
    let out = build_and_run(
        "stress_spsc_ring",
        r#"module StressSpscRing

import std.sync.channel

def main -> Int64
  ring = SpscRingI64.new
  assert ring.capacity == 255_u64 && ring.empty?

  # Cycle 15,000 items in bursts across the 255-slot ring wrap-around boundary
  pushed = 0
  popped = 0
  expected_next = 1
  acc = 0
  while popped < 15000
    # Push up to 200 items or until full / 15000 reached
    burst = 0
    while burst < 200 && pushed < 15000 && !ring.full?
      pushed += 1
      assert ring.push!(pushed)
      burst += 1
    end
    # Pop all currently buffered items and verify strict FIFO ordering
    while true
      val = ring.pop! or break
      assert val == expected_next
      expected_next += 1
      acc += val
      popped += 1
    end
  end
  assert ring.empty? && popped == 15000
  # sum(1..=15000) = 15000 * 15001 / 2 = 112507500
  assert acc == 112507500

  puts "SPSC_RING_OK:#{popped}:#{acc}"
  0
end
"#,
    );
    assert_eq!(out, "SPSC_RING_OK:15000:112507500");
}

#[test]
fn stress_mutex_i64_8_threads_16000_increments() {
    let out = build_and_run(
        "stress_mutex_8t",
        r#"module StressMutex8t

import std.sync.mutex

def bump(m: MutexI64, n: Int64) -> Int64
  i = 0
  while i < n
    _ = m.add!(1)
    i += 1
  end
  n
end

def main -> Int64
  m = MutexI64.new(0)
  task_scope do |s|
    t1 = s.spawn { bump(m, 2000) }
    t2 = s.spawn { bump(m, 2000) }
    t3 = s.spawn { bump(m, 2000) }
    t4 = s.spawn { bump(m, 2000) }
    t5 = s.spawn { bump(m, 2000) }
    t6 = s.spawn { bump(m, 2000) }
    t7 = s.spawn { bump(m, 2000) }
    t8 = s.spawn { bump(m, 2000) }
    _ = t1.join + t2.join + t3.join + t4.join + t5.join + t6.join + t7.join + t8.join
  end
  assert m.get == 16000

  puts "MUTEX_8T_OK:#{m.get}"
  0
end
"#,
    );
    assert_eq!(out, "MUTEX_8T_OK:16000");
}

#[test]
fn stress_raw_mutex_6_threads_protecting_shared_invariant() {
    let out = build_and_run(
        "stress_raw_mutex",
        r#"module StressRawMutex

import std.sync.mutex
import std.sync.atomic

def worker(mtx: Mutex, a: AtomicI64, b: AtomicI64, iters: Int64) -> Int64
  i = 0
  while i < iters
    mtx.lock!
    va = a.load
    vb = b.load
    assert va == vb
    a.store!(va + 1)
    b.store!(vb + 1)
    mtx.unlock!
    i += 1
  end
  iters
end

def main -> Int64
  mtx = Mutex.new
  a = AtomicI64.new(0)
  b = AtomicI64.new(0)
  task_scope do |s|
    t1 = s.spawn { worker(mtx, a, b, 1000) }
    t2 = s.spawn { worker(mtx, a, b, 1000) }
    t3 = s.spawn { worker(mtx, a, b, 1000) }
    t4 = s.spawn { worker(mtx, a, b, 1000) }
    t5 = s.spawn { worker(mtx, a, b, 1000) }
    t6 = s.spawn { worker(mtx, a, b, 1000) }
    _ = t1.join + t2.join + t3.join + t4.join + t5.join + t6.join
  end
  assert a.load == 6000 && b.load == 6000

  puts "RAW_MUTEX_OK:#{a.load}"
  0
end
"#,
    );
    assert_eq!(out, "RAW_MUTEX_OK:6000");
}

#[test]
fn stress_rwlock_6_readers_2_writers_contention() {
    let out = build_and_run(
        "stress_rwlock",
        r#"module StressRwLock

import std.sync.mutex
import std.sync.atomic

def writer(rw: RwLock, x: AtomicI64, y: AtomicI64, iters: Int64) -> Int64
  i = 0
  while i < iters
    rw.write_lock!
    v = x.load + 1
    x.store!(v)
    y.store!(v)
    rw.unlock!
    i += 1
  end
  iters
end

def reader(rw: RwLock, x: AtomicI64, y: AtomicI64, iters: Int64) -> Int64
  i = 0
  while i < iters
    rw.read_lock!
    vx = x.load
    vy = y.load
    assert vx == vy
    rw.unlock!
    i += 1
  end
  iters
end

def main -> Int64
  rw = RwLock.new
  x = AtomicI64.new(0)
  y = AtomicI64.new(0)
  task_scope do |s|
    w1 = s.spawn { writer(rw, x, y, 500) }
    w2 = s.spawn { writer(rw, x, y, 500) }
    r1 = s.spawn { reader(rw, x, y, 500) }
    r2 = s.spawn { reader(rw, x, y, 500) }
    r3 = s.spawn { reader(rw, x, y, 500) }
    r4 = s.spawn { reader(rw, x, y, 500) }
    r5 = s.spawn { reader(rw, x, y, 500) }
    r6 = s.spawn { reader(rw, x, y, 500) }
    _ = w1.join + w2.join + r1.join + r2.join + r3.join + r4.join + r5.join + r6.join
  end
  assert x.load == 1000 && y.load == 1000

  puts "RWLOCK_OK:#{x.load}"
  0
end
"#,
    );
    assert_eq!(out, "RWLOCK_OK:1000");
}

#[test]
fn stress_barrier_6_threads_10_generations() {
    let out = build_and_run(
        "stress_barrier",
        r#"module StressBarrier

import std.sync.mutex
import std.sync.atomic

def phase_worker(bar: Barrier, ctr: AtomicI64, phases: Int64) -> Int64
  leaders = 0
  p = 0
  while p < phases
    _ = ctr.fetch_add!(1)
    if bar.wait!
      leaders += 1
    end
    # After barrier, all 6 threads must have completed this phase
    assert ctr.load >= (p + 1) * 6
    p += 1
  end
  leaders
end

def main -> Int64
  bar = Barrier.new(6)
  ctr = AtomicI64.new(0)
  total_leaders = task_scope do |s|
    t1 = s.spawn { phase_worker(bar, ctr, 10) }
    t2 = s.spawn { phase_worker(bar, ctr, 10) }
    t3 = s.spawn { phase_worker(bar, ctr, 10) }
    t4 = s.spawn { phase_worker(bar, ctr, 10) }
    t5 = s.spawn { phase_worker(bar, ctr, 10) }
    t6 = s.spawn { phase_worker(bar, ctr, 10) }
    t1.join + t2.join + t3.join + t4.join + t5.join + t6.join
  end
  assert total_leaders == 10 && ctr.load == 60

  puts "BARRIER_OK:#{total_leaders}:#{ctr.load}"
  0
end
"#,
    );
    assert_eq!(out, "BARRIER_OK:10:60");
}

#[test]
fn stress_semaphore_bounded_concurrency_6_threads_2_permits() {
    let out = build_and_run(
        "stress_semaphore",
        r#"module StressSemaphore

import std.sync.mutex
import std.sync.atomic
import std.sync.thread

def sem_worker(sem: Semaphore, active: AtomicI64, done: AtomicI64, iters: Int64) -> Int64
  i = 0
  while i < iters
    sem.acquire!
    cur = active.fetch_add!(1) + 1
    assert cur <= 2
    thread.yield_now!
    _ = active.fetch_sub!(1)
    _ = done.fetch_add!(1)
    sem.release!
    i += 1
  end
  iters
end

def main -> Int64
  sem = Semaphore.new(2)
  active = AtomicI64.new(0)
  done = AtomicI64.new(0)
  task_scope do |s|
    t1 = s.spawn { sem_worker(sem, active, done, 200) }
    t2 = s.spawn { sem_worker(sem, active, done, 200) }
    t3 = s.spawn { sem_worker(sem, active, done, 200) }
    t4 = s.spawn { sem_worker(sem, active, done, 200) }
    t5 = s.spawn { sem_worker(sem, active, done, 200) }
    t6 = s.spawn { sem_worker(sem, active, done, 200) }
    _ = t1.join + t2.join + t3.join + t4.join + t5.join + t6.join
  end
  assert active.load == 0 && done.load == 1200 && sem.available == 2

  puts "SEM_OK:#{done.load}"
  0
end
"#,
    );
    assert_eq!(out, "SEM_OK:1200");
}

#[test]
fn stress_locked_string_6_threads_swap_and_read() {
    let out = build_and_run(
        "stress_locked_str",
        r#"module StressLockedStr

import std.prelude
import std.sync.mutex

def swap_worker(box: Locked[String], id: Int64, iters: Int64) -> Int64
  i = 0
  while i < iters
    box.lock! do |mut cur|
      assert !cur.empty?
      cur = "thread_#{id}_heap_string_iteration_#{i}"
    end
    i += 1
  end
  iters
end

def main -> Int64
  box = Locked[String].new("initial_heap_payload_value_seed".to_string)
  total = task_scope do |s|
    t1 = s.spawn { swap_worker(box, 1, 250) }
    t2 = s.spawn { swap_worker(box, 2, 250) }
    t3 = s.spawn { swap_worker(box, 3, 250) }
    t4 = s.spawn { swap_worker(box, 4, 250) }
    t5 = s.spawn { swap_worker(box, 5, 250) }
    t6 = s.spawn { swap_worker(box, 6, 250) }
    t1.join + t2.join + t3.join + t4.join + t5.join + t6.join
  end
  assert total == 1500 && box.lock! { |s| !s.empty? }

  puts "LOCKED_STR_OK:#{total}"
  0
end
"#,
    );
    assert_eq!(out, "LOCKED_STR_OK:1500");
}

#[test]
fn stress_once_cell_8_threads_racing_single_winner() {
    let out = build_and_run(
        "stress_once_cell",
        r#"module StressOnceCell

import std.prelude
import std.sync.mutex

def race_once(cell: OnceCell[String], tag: StrView) -> Int64
  w = if cell.set!(tag.to_string) then 1 else 0 end
  got = cell.get_or_init!("never_used".to_string)
  assert !got.empty?
  w
end

def main -> Int64
  round = 0
  total_winners = 0
  while round < 20
    cell = OnceCell[String].new
    winners = task_scope do |s|
      t1 = s.spawn { race_once(cell, "winner-1-payload") }
      t2 = s.spawn { race_once(cell, "winner-2-payload") }
      t3 = s.spawn { race_once(cell, "winner-3-payload") }
      t4 = s.spawn { race_once(cell, "winner-4-payload") }
      t5 = s.spawn { race_once(cell, "winner-5-payload") }
      t6 = s.spawn { race_once(cell, "winner-6-payload") }
      t7 = s.spawn { race_once(cell, "winner-7-payload") }
      t8 = s.spawn { race_once(cell, "winner-8-payload") }
      t1.join + t2.join + t3.join + t4.join + t5.join + t6.join + t7.join + t8.join
    end
    assert winners == 1 && cell.is_init?
    total_winners += winners
    round += 1
  end
  assert total_winners == 20

  puts "ONCE_CELL_OK:#{total_winners}"
  0
end
"#,
    );
    assert_eq!(out, "ONCE_CELL_OK:20");
}

#[test]
fn stress_atomic_i64_8_threads_cas_retry_loop() {
    let out = build_and_run(
        "stress_atomic_cas",
        r#"module StressAtomicCas

import std.sync.atomic

def cas_inc(ctr: AtomicI64, n: Int64) -> Int64
  i = 0
  while i < n
    while true
      cur = ctr.load
      break if ctr.compare_exchange!(cur, cur + 1)
    end
    i += 1
  end
  n
end

def main -> Int64
  ctr = AtomicI64.new(0)
  task_scope do |s|
    t1 = s.spawn { cas_inc(ctr, 1000) }
    t2 = s.spawn { cas_inc(ctr, 1000) }
    t3 = s.spawn { cas_inc(ctr, 1000) }
    t4 = s.spawn { cas_inc(ctr, 1000) }
    t5 = s.spawn { cas_inc(ctr, 1000) }
    t6 = s.spawn { cas_inc(ctr, 1000) }
    t7 = s.spawn { cas_inc(ctr, 1000) }
    t8 = s.spawn { cas_inc(ctr, 1000) }
    _ = t1.join + t2.join + t3.join + t4.join + t5.join + t6.join + t7.join + t8.join
  end
  assert ctr.load == 8000

  puts "ATOMIC_CAS_OK:#{ctr.load}"
  0
end
"#,
    );
    assert_eq!(out, "ATOMIC_CAS_OK:8000");
}

#[test]
fn stress_atomic_u64_6_threads_fetch_add_and_fetch_xor() {
    let out = build_and_run(
        "stress_atomic_u64",
        r#"module StressAtomicU64

import std.sync.atomic

def u64_worker(sum_a: AtomicU64, xor_a: AtomicU64, bit_mask: UInt64) -> Int64
  i = 0
  while i < 1001
    _ = sum_a.fetch_add!(1_u64)
    _ = xor_a.fetch_xor!(bit_mask)
    i += 1
  end
  1
end

def main -> Int64
  sum_a = AtomicU64.new(0_u64)
  xor_a = AtomicU64.new(0_u64)
  # Each thread flips its unique bit 1001 (odd) times => final xor == 0x3F
  task_scope do |s|
    t1 = s.spawn { u64_worker(sum_a, xor_a, 1_u64) }
    t2 = s.spawn { u64_worker(sum_a, xor_a, 2_u64) }
    t3 = s.spawn { u64_worker(sum_a, xor_a, 4_u64) }
    t4 = s.spawn { u64_worker(sum_a, xor_a, 8_u64) }
    t5 = s.spawn { u64_worker(sum_a, xor_a, 16_u64) }
    t6 = s.spawn { u64_worker(sum_a, xor_a, 32_u64) }
    _ = t1.join + t2.join + t3.join + t4.join + t5.join + t6.join
  end
  assert sum_a.load == 6006_u64
  assert xor_a.load == 0x3F_u64

  puts "ATOMIC_U64_OK:#{sum_a.load}:#{xor_a.load}"
  0
end
"#,
    );
    assert_eq!(out, "ATOMIC_U64_OK:6006:63");
}

#[test]
fn stress_atomic_bool_8_threads_spinlock_mutual_exclusion() {
    let out = build_and_run(
        "stress_spinlock",
        r#"module StressSpinlock

import std.sync.atomic
import std.core.cpu

def spin_inc(lock: AtomicBool, val: AtomicI64, n: Int64) -> Int64
  i = 0
  while i < n
    while !lock.compare_exchange!(false, true)
      cpu.spin_hint
    end
    cur = val.load_ord(ORDER_RELAXED)
    val.store_ord!(cur + 1, ORDER_RELAXED)
    lock.store_ord!(false, ORDER_RELEASE)
    i += 1
  end
  n
end

def main -> Int64
  lock = AtomicBool.new(false)
  val = AtomicI64.new(0)
  task_scope do |s|
    t1 = s.spawn { spin_inc(lock, val, 500) }
    t2 = s.spawn { spin_inc(lock, val, 500) }
    t3 = s.spawn { spin_inc(lock, val, 500) }
    t4 = s.spawn { spin_inc(lock, val, 500) }
    t5 = s.spawn { spin_inc(lock, val, 500) }
    t6 = s.spawn { spin_inc(lock, val, 500) }
    t7 = s.spawn { spin_inc(lock, val, 500) }
    t8 = s.spawn { spin_inc(lock, val, 500) }
    _ = t1.join + t2.join + t3.join + t4.join + t5.join + t6.join + t7.join + t8.join
  end
  assert val.load == 4000 && !lock.load

  puts "SPINLOCK_OK:#{val.load}"
  0
end
"#,
    );
    assert_eq!(out, "SPINLOCK_OK:4000");
}

#[test]
fn stress_atomic_u128_cas_swap_and_pack_unpack_loop() {
    let out = build_and_run(
        "stress_atomic_u128",
        r#"module StressAtomicU128

import std.sync.atomic

def main -> Int64
  a = AtomicU128.new(AtomicU128.pack(0_u64, 1_u64))
  i: UInt64 = 0_u64
  while i < 5000_u64
    cur = a.load
    lo = AtomicU128.unpack_lo(cur)
    hi = AtomicU128.unpack_hi(cur)
    assert lo == i && hi == i + 1_u64
    nxt = AtomicU128.pack(i + 1_u64, i + 2_u64)
    assert a.compare_exchange!(cur, nxt)
    i += 1_u64
  end
  final_v = a.swap!(AtomicU128.pack(99_u64, 100_u64))
  assert AtomicU128.unpack_lo(final_v) == 5000_u64
  assert AtomicU128.unpack_hi(final_v) == 5001_u64
  assert AtomicU128.unpack_lo(a.load) == 99_u64

  puts "ATOMIC_U128_OK:#{AtomicU128.unpack_lo(final_v)}"
  0
end
"#,
    );
    assert_eq!(out, "ATOMIC_U128_OK:5000");
}

#[test]
fn stress_task_scope_nested_fanout_and_auto_join() {
    let out = build_and_run(
        "stress_nested_scope",
        r#"module StressNestedScope

import std.sync.atomic

def inner_fanout(base: Int64, bg_done: AtomicI64) -> Int64
  task_scope do |inner|
    a = inner.spawn { base + 1 }
    b = inner.spawn { base + 2 }
    c = inner.spawn { base + 3 }
    # Unjoined background task MUST finish before inner task_scope exits
    _bg = inner.spawn do
      _ = bg_done.fetch_add!(1)
      0
    end
    a.join + b.join + c.join
  end
end

def main -> Int64
  bg_done = AtomicI64.new(0)
  total = task_scope do |outer|
    w1 = outer.spawn { inner_fanout(10, bg_done) }
    w2 = outer.spawn { inner_fanout(20, bg_done) }
    w3 = outer.spawn { inner_fanout(30, bg_done) }
    w4 = outer.spawn { inner_fanout(40, bg_done) }
    w1.join + w2.join + w3.join + w4.join
  end
  # (11+12+13) + (21+22+23) + (31+32+33) + (41+42+43) = 36 + 66 + 96 + 126 = 324
  assert total == 324
  assert bg_done.load == 4

  puts "NESTED_SCOPE_OK:#{total}:#{bg_done.load}"
  0
end
"#,
    );
    assert_eq!(out, "NESTED_SCOPE_OK:324:4");
}

#[test]
fn stress_par_parallel_reductions_large_arrays_20000() {
    let out = build_and_run(
        "stress_par_20k",
        r#"module StressPar20k

import std.sync.par
import std.math

def main -> Int64
  n = 20000
  ints = Array[Int64].with_capacity(n.to_u64)
  fa = Array[Float64].with_capacity(n.to_u64)
  fb = Array[Float64].with_capacity(n.to_u64)
  i = 1
  while i <= n
    ints.push!(i)
    fa.push!(1.5)
    fb.push!(2.0)
    i += 1
  end

  # sum(1..=20000) = 20000 * 20001 / 2 = 200010000
  s4 = par.sum_i64_with_threads(ints, 4)
  s8 = par.sum_i64_with_threads(ints, 8)
  assert s4 == 200010000 && s8 == 200010000
  assert (par.min_i64_with_threads(ints, 4) ?? 0) == 1
  assert (par.max_i64_with_threads(ints, 4) ?? 0) == 20000

  assert math.approx_eq?(par.sum_f64_with_threads(fa, 4), 30000.0, 0.001)
  assert math.approx_eq?(par.dot_f64_with_threads(fa, fb, 4), 60000.0, 0.001)
  assert math.approx_eq?(par.dot_f64_with_threads(fa, fb, 8), 60000.0, 0.001)

  # Regression #60.2: multi-thread in-place scale across all chunks on 20,000 elements
  par.scale_f64_with_threads!(mut fa, 4.0, 4)
  assert math.approx_eq?(fa[0], 6.0, 0.0001)
  assert math.approx_eq?(fa[5000], 6.0, 0.0001)
  assert math.approx_eq?(fa[10000], 6.0, 0.0001)
  assert math.approx_eq?(fa[19999], 6.0, 0.0001)
  assert math.approx_eq?(par.sum_f64_with_threads(fa, 4), 120000.0, 0.001)

  par.scale_f64_with_threads!(mut fa, 0.5, 8)
  assert math.approx_eq?(par.sum_f64_with_threads(fa, 8), 60000.0, 0.001)

  puts "PAR_20K_OK:#{s8}"
  0
end
"#,
    );
    assert_eq!(out, "PAR_20K_OK:200010000");
}

#[test]
fn stress_reactor_pollset_multi_pipe_and_timer_queue_100_timers() {
    let out = build_and_run(
        "stress_reactor",
        r#"module StressReactor

import std.os.sys
import std.sync.reactor
import std.sync.thread

def main -> Int64
  # Multiplex 4 POSIX pipes with PollSet
  p1 = Pipe.create or return 1
  p2 = Pipe.create or return 1
  p3 = Pipe.create or return 1
  p4 = Pipe.create or return 1

  ps = PollSet.new
  ps.register!(p1.read_fd, POLL_IN)
  ps.register!(p2.read_fd, POLL_IN)
  ps.register!(p3.read_fd, POLL_IN)
  ps.register!(p4.read_fd, POLL_IN)
  assert ps.count == 4

  assert p1.write_str!("a").ok?
  assert p3.write_str!("c").ok?
  evs = ps.poll!(50) or return 1
  assert evs.size == 2_u64

  assert p2.write_str!("b").ok?
  assert p4.write_str!("d").ok?
  evs2 = ps.poll!(50) or return 1
  assert evs2.size == 4_u64

  p1.close!
  p2.close!
  p3.close!
  p4.close!

  # TimerQueue stress: schedule 100 timers, cancel even ones, expire remaining 50
  tq = TimerQueue.new
  ids = Array[Int64].new
  i = 0
  while i < 100
    ids.push!(tq.schedule_after_ms!(1))
    i += 1
  end
  assert tq.active_count == 100

  j = 0
  while j < 100
    if j % 2 == 0
      assert tq.cancel!(ids[j])
    end
    j += 1
  end
  assert tq.active_count == 50

  thread.sleep_ms(6)
  fired = tq.pop_expired!
  assert fired.size == 50_u64 && tq.empty?

  puts "REACTOR_STRESS_OK:#{evs2.size}:#{fired.size}"
  0
end
"#,
    );
    assert_eq!(out, "REACTOR_STRESS_OK:4:50");
}

#[test]
fn stress_drop_custom_raii_exact_count_5000_iters_and_take_move() {
    let out = build_and_run(
        "stress_drop_raii",
        r#"module StressDropRaii

import std.os.ffi

struct TrackedObj
  id: Int64
  label: String
  counter_ptr: RawPtr
end

impl Drop for TrackedObj
  def drop!
    _ = Atomic.fetch_add_i64(@counter_ptr, 1)
  end
end

def consume(take obj: TrackedObj) -> Int64
  obj.id
end

def early_exit_helper(ptr: RawPtr, flag: Bool) -> Int64
  _a = TrackedObj.new(id: 1, label: "early_exit_heap_label_a_1234567890".to_string, counter_ptr: ptr)
  return 10 if flag
  _b = TrackedObj.new(id: 2, label: "early_exit_heap_label_b_1234567890".to_string, counter_ptr: ptr)
  20
end

trusted(reason: "stress test allocates raw atomic counter buffer")
def main -> Int64
  ptr = ffi.alloc(8_u64)
  assert !ffi.null?(ptr)
  Atomic.store_i64(ptr, 0)
  created = 0

  i = 0
  while i < 2000
    # 1. Local scope drop
    _local = TrackedObj.new(id: i, label: "local_heap_string_payload_#{i}".to_string, counter_ptr: ptr)
    created += 1

    # 2. Ownership transfer via `take` (must drop ONCE, zero double-drop!)
    moved = TrackedObj.new(id: i + 10000, label: "moved_heap_string_payload_#{i}".to_string, counter_ptr: ptr)
    created += 1
    assert consume(take moved) == i + 10000

    # 3. Early return drops only already-initialized locals
    if i % 2 == 0
      assert early_exit_helper(ptr, true) == 10
      created += 1
    else
      assert early_exit_helper(ptr, false) == 20
      created += 2
    end

    i += 1
  end

  # Exact 1:1 drop-to-creation parity (2000*2 + 1000*1 + 1000*2 = 7000)
  drops = Atomic.load_i64(ptr)
  ffi.free(ptr)
  assert created == 7000
  assert drops == created

  puts "DROP_RAII_OK:#{created}:#{drops}"
  0
end
"#,
    );
    assert_eq!(out, "DROP_RAII_OK:7000:7000");
}

#[test]
fn stress_memory_string_and_stringbuf_churn_5000_iters() {
    let out = build_and_run(
        "stress_str_churn",
        r#"module StressStrChurn

def main -> Int64
  total_len = 0
  i = 0
  while i < 5000
    # Mix of SSO short strings and heap strings + String growth
    short = "s#{i}"
    mut sb = String.new
    sb.push!("prefix_demantoid_heap_churn_")
    sb.push!(short.as_str)
    sb.push!("_suffix_exceeding_sso_limit")
    total_len += sb.size.to_int
    i += 1
  end
  assert total_len > 250000

  puts "STR_CHURN_OK:#{i}:#{total_len}"
  0
end
"#,
    );
    assert!(out.starts_with("STR_CHURN_OK:5000:"), "got {out}");
}

#[test]
fn stress_memory_array_nested_growth_and_shrink_churn() {
    let out = build_and_run(
        "stress_array_nested",
        r#"module StressArrayNested

def main -> Int64
  total_items = 0
  round = 0
  while round < 300
    outer = Array[Array[String]].new
    i = 0
    while i < 10
      inner = Array[String].new
      j = 0
      while j < 8
        inner.push!("nested_heap_elem_#{round}_#{i}_#{j}")
        j += 1
      end
      outer.push!(take inner)
      i += 1
    end
    assert outer.size == 10_u64 && outer[9].size == 8_u64
    total_items += 80
    round += 1
  end
  assert total_items == 24000

  puts "ARRAY_NESTED_OK:#{total_items}"
  0
end
"#,
    );
    assert_eq!(out, "ARRAY_NESTED_OK:24000");
}

#[test]
fn stress_memory_map_insert_update_delete_rehash_churn() {
    let out = build_and_run(
        "stress_map_churn",
        r#"module StressMapChurn

import std.prelude
import std.col.map

def main -> Int64
  m = Map[String, Int64].new
  # Insert 2,000 keys (triggers multiple resizes/rehashes)
  i = 0
  while i < 2000
    m.set!("key_number_#{i}", i * 3)
    i += 1
  end
  assert m.size == 2000

  # Update every key
  i = 0
  while i < 2000
    m.set!("key_number_#{i}", i * 5)
    i += 1
  end
  assert m.size == 2000

  # Delete even keys (1,000 tombstones)
  i = 0
  while i < 2000
    if i % 2 == 0
      assert (m.delete!("key_number_#{i}") ?? -1) == i * 5
    end
    i += 1
  end
  assert m.size == 1000

  # Re-insert deleted keys & verify all 2,000 keys exact
  i = 0
  while i < 2000
    if i % 2 == 0
      m.set!("key_number_#{i}", i * 7)
    end
    i += 1
  end
  assert m.size == 2000

  sum = 0
  i = 0
  while i < 2000
    got = m.get("key_number_#{i}") or return 1
    expected = if i % 2 == 0 then i * 7 else i * 5 end
    assert got == expected
    sum += got
    i += 1
  end

  puts "MAP_CHURN_OK:#{m.size}:#{sum}"
  0
end
"#,
    );
    assert_eq!(out, "MAP_CHURN_OK:2000:11993000");
}

#[test]
fn stress_memory_set_churn_and_algebra_loops() {
    let out = build_and_run(
        "stress_set_churn",
        r#"module StressSetChurn

import std.prelude
import std.col.set

def main -> Int64
  acc = 0
  round = 0
  while round < 200
    a = Set[String].new
    b = Set[String].new
    i = 0
    while i < 20
      _ = a.add!("item_heap_str_#{i}")
      _ = b.add!("item_heap_str_#{i + 10}")
      i += 1
    end
    u = a.union(b)
    inter = a.intersection(b)
    diff = a.difference(b)
    assert u.size == 30 && inter.size == 10 && diff.size == 10
    acc += u.size + inter.size + diff.size
    round += 1
  end
  assert acc == 10000

  puts "SET_CHURN_OK:#{acc}"
  0
end
"#,
    );
    assert_eq!(out, "SET_CHURN_OK:10000");
}

#[test]
fn stress_memory_deque_and_binary_heap_churn_3000_ops() {
    let out = build_and_run(
        "stress_deque_heap",
        r#"module StressDequeHeap

import std.prelude
import std.col.deque

def main -> Int64
  dq = Deque[String].new
  i = 0
  while i < 1500
    dq.push_back!("back_payload_string_#{i}")
    dq.push_front!("front_payload_string_#{i}")
    if i % 3 == 0
      assert dq.pop_front!.some?
      assert dq.pop_back!.some?
    end
    i += 1
  end
  assert dq.size == 2000
  dq.clear!
  assert dq.empty?

  # BinaryHeap 2,000 items pushed in pseudo-random order, popped monotonically
  h = BinaryHeap[Int64].new
  x = 1234567
  j = 0
  while j < 2000
    x = (x * 1103515245 + 12345) & 0x7FFFFFFF
    h.push!(x)
    j += 1
  end
  assert h.size == 2000
  prev = h.pop! or return 1
  second = h.pop! or return 1
  asc = prev <= second
  prev = second
  popped = 2
  while true
    cur = h.pop! or break
    if asc
      assert cur >= prev
    else
      assert cur <= prev
    end
    prev = cur
    popped += 1
  end
  assert popped == 2000

  puts "DEQUE_HEAP_CHURN_OK:#{popped}"
  0
end
"#,
    );
    assert_eq!(out, "DEQUE_HEAP_CHURN_OK:2000");
}

#[test]
fn stress_memory_lru_cache_eviction_churn_2000_ops() {
    let out = build_and_run(
        "stress_lru_churn",
        r#"module StressLruChurn

import std.prelude
import std.col.deque

def main -> Int64
  # Regression #60.1 & #63: LruCache[String, String] under 2,000 puts/gets triggering >1,960
  # evictions of heap String keys & values — zero UAF / double-free!
  lru = LruCache[String, String].with_capacity(32)
  i = 0
  while i < 2000
    k = "cache_key_long_prefix_#{i}"
    v = "cache_val_heap_payload_number_#{i}"
    lru.put!(take k, take v)
    assert lru.size <= 32
    # Keep key 0 hot on every 10th step once inserted
    if i > 0 && i % 10 == 0
      assert (lru.get!("cache_key_long_prefix_0".to_string) ?? "") == "cache_val_heap_payload_number_0"
    end
    i += 1
  end
  assert lru.size == 32
  # Key 0 was refreshed every 10 ops (< cap 32), so it must still be resident and uncorrupted!
  assert (lru.get!("cache_key_long_prefix_0".to_string) ?? "") == "cache_val_heap_payload_number_0"
  # Key 1999 (most recent) must be resident; key 1 must have been evicted
  assert (lru.get!("cache_key_long_prefix_1999".to_string) ?? "") == "cache_val_heap_payload_number_1999"
  assert !lru.has?("cache_key_long_prefix_1".to_string)

  # Also verify LruCache[String, Int64] heap String key evictions & drop
  lru_si = LruCache[String, Int64].with_capacity(16)
  j = 0
  while j < 500
    lru_si.put!("si_heap_key_prefix_#{j}", j * 3)
    j += 1
  end
  assert lru_si.size == 16 && (lru_si.get!("si_heap_key_prefix_499".to_string) ?? -1) == 1497

  puts "LRU_CHURN_OK:#{lru.size}:#{lru_si.size}"
  0
end
"#,
    );
    assert_eq!(out, "LRU_CHURN_OK:32:16");
}

#[test]
fn stress_drop_struct_move_into_ctor_rejects_use_after_move() {
    // Regression #60.3: moving a custom-Drop struct (`AtomicI64`) into a struct constructor
    // marks the local moved (catching use-after-move at compile time) and drops it exactly once.
    let root = repo_root();
    let dm = dm_bin();
    let tmp = TempDirGuard::new("drop_ctor_move");

    let bad_src = tmp.path().join("uaf_bad.dm");
    fs::write(
        &bad_src,
        r##"module UafBad

import std.sync.atomic

struct Holder
  a: AtomicI64
end

def main -> Int64
  a = AtomicI64.new(0)
  if true
    _h = Holder.new(a: a)
  end
  puts "#{a.load}"
  0
end
"##,
    )
    .unwrap();

    let chk = Command::new(&dm)
        .current_dir(&root)
        .args(["check", bad_src.to_str().unwrap()])
        .output()
        .expect("dm check uaf_bad");
    assert!(
        !chk.status.success(),
        "use-after-move of custom-Drop AtomicI64 after struct ctor MUST fail dm check"
    );

    // Valid ownership transfer into Holder (without subsequent use of moved `a`) runs & drops cleanly
    let out = build_and_run(
        "drop_ctor_move_ok",
        r#"module DropCtorMoveOk

import std.sync.atomic

struct Holder
  a: AtomicI64
end

def main -> Int64
  i = 0
  sum = 0
  while i < 200
    a = AtomicI64.new(i)
    h = Holder.new(a: a)
    sum += h.a.load
    i += 1
  end
  assert sum == 19900
  puts "DROP_CTOR_MOVE_OK:#{sum}"
  0
end
"#,
    );
    assert_eq!(out, "DROP_CTOR_MOVE_OK:19900");
}

#[test]
fn stress_memory_pool_insert_remove_generation_churn_2000_ops() {
    let out = build_and_run(
        "stress_pool_churn",
        r#"module StressPoolChurn

def main -> Int64
  pool = Pool[String].new
  total = 0
  i = 0
  while i < 2000
    h1 = pool.insert!("pool_item_a_heap_#{i}")
    h2 = pool.insert!("pool_item_b_heap_#{i}")
    assert pool[h1] == "pool_item_a_heap_#{i}"
    assert pool[h2] == "pool_item_b_heap_#{i}"
    pool.remove!(h1)
    h3 = pool.insert!("pool_item_c_heap_#{i}")
    assert pool[h3] == "pool_item_c_heap_#{i}"
    pool.remove!(h2)
    pool.remove!(h3)
    total += 3
    i += 1
  end
  assert total == 6000

  puts "POOL_CHURN_OK:#{total}"
  0
end
"#,
    );
    assert_eq!(out, "POOL_CHURN_OK:6000");
}

#[test]
fn stress_memory_value_arena_json_parse_drop_churn_500_iters() {
    let out = build_and_run(
        "stress_arena_json",
        r#"module StressArenaJson

import std.data.json
import std.data.value

def main -> Int64
  acc = 0
  i = 0
  while i < 500
    doc = "{\"id\":#{i},\"nested\":{\"tags\":[\"alpha\",\"beta\",\"gamma\"],\"flag\":true},\"label\":\"payload_#{i}\"}"
    arena = json.parse(doc.as_str) or return 1
    id_node = arena.path(arena.root, "id") or return 1
    id_v = arena.as_int(id_node) or return 1
    assert id_v == i
    rt = json.stringify(arena)
    assert rt.size > 40_u64
    acc += id_v
    i += 1
  end
  # sum(0..499) = 499 * 500 / 2 = 124750
  assert acc == 124750

  puts "ARENA_JSON_CHURN_OK:#{acc}"
  0
end
"#,
    );
    assert_eq!(out, "ARENA_JSON_CHURN_OK:124750");
}

#[test]
fn stress_memory_multithreaded_heap_alloc_and_drop_6_threads() {
    let out = build_and_run(
        "stress_mt_heap",
        r#"module StressMtHeap

import std.prelude
import std.col.map
import std.data.json
import std.io.compress

def heap_worker(tid: Int64, rounds: Int64) -> Int64
  acc = 0
  r = 0
  while r < rounds
    # Per-thread Map + String + JSON ValueArena + Gzip compress/decompress + Drop
    m = Map[String, Int64].new
    k = 0
    while k < 20
      m.set!("t#{tid}_r#{r}_k#{k}", k + tid)
      k += 1
    end
    acc += m.get("t#{tid}_r#{r}_k10") ?? 0

    doc = "{\"t\":#{tid},\"r\":#{r},\"arr\":[1,2,3]}"
    a = json.parse(doc.as_str) or return -1
    t_node = a.path(a.root, "t") or return -1
    assert (a.as_int(t_node) ?? -1) == tid

    raw = "mt_compress_payload_thread_#{tid}_round_#{r}_repeat_repeat".as_bytes.to_array
    gz = compress.gzip_compress(raw)
    back = compress.gzip_decompress(gz, 4096) or return -1
    assert back.size == raw.size
    r += 1
  end
  acc
end

def main -> Int64
  total = task_scope do |s|
    t1 = s.spawn { heap_worker(1, 40) }
    t2 = s.spawn { heap_worker(2, 40) }
    t3 = s.spawn { heap_worker(3, 40) }
    t4 = s.spawn { heap_worker(4, 40) }
    t5 = s.spawn { heap_worker(5, 40) }
    t6 = s.spawn { heap_worker(6, 40) }
    t1.join + t2.join + t3.join + t4.join + t5.join + t6.join
  end
  # Each thread adds 40 * (10 + tid): 40 * (11+12+13+14+15+16) = 40 * 81 = 3240
  assert total == 3240

  puts "MT_HEAP_OK:#{total}"
  0
end
"#,
    );
    assert_eq!(out, "MT_HEAP_OK:3240");
}

#[test]
fn stress_take_field_reassign_nested_array_dm_alloc_debug_o0_and_o3_lto_full() {
    // Regression for `out = take @field; @field = Pending.empty; out` UAF/double-free
    // under DM_ALLOC_DEBUG=1 across both `dm run` (-O0) and `dm build -O3 --lto full`,
    // including `Locked[T].lock!` guard `take inner; inner = Pending.empty`.
    let root = repo_root();
    let dm = dm_bin();
    let tmp = TempDirGuard::new("take_field_repro");
    let src_path = tmp.path().join("repro_take_field.dm");
    fs::write(
        &src_path,
        r##"module ReproTakeField

import std.sync.mutex

struct Seg
  off: UInt64
end

struct Pending
  active: Bool
  segs: Array[Seg]
end

impl Pending
  pub def empty -> Pending
    Pending.new(active: false, segs: Array[Seg].new)
  end
end

struct Holder
  p: Pending
end

impl Holder
  pub def set_p!(off: UInt64)
    mut segs = Array[Seg].new
    segs.push!(Seg.new(off: off))
    segs.push!(Seg.new(off: off + 1_u64))
    @p = Pending.new(active: true, segs: take segs)
  end

  pub def take_p! -> Pending
    out = take @p
    @p = Pending.empty
    out
  end
end

def main -> Int64
  mut h = Holder.new(p: Pending.empty)
  mut sum = 0_u64
  mut i = 0_u64
  while i < 200_u64
    h.set_p!(42_u64 + i)
    got = h.take_p!
    assert got.active && got.segs.size == 2_u64
    assert got.segs[0].off == 42_u64 + i
    assert got.segs[1].off == 43_u64 + i
    assert !h.p.active && h.p.segs.size == 0_u64
    sum += got.segs[0].off
    i += 1_u64
  end

  # Also verify `take` inside `Locked[Pending].lock!` guard followed by reassignment
  mut s0 = Array[Seg].new
  s0.push!(Seg.new(off: 42_u64))
  locked = Locked[Pending].new(Pending.new(active: true, segs: take s0))
  taken_locked = locked.lock! do |mut inner|
    out = take inner
    inner = Pending.empty
    out
  end
  assert taken_locked.active && taken_locked.segs.size == 1_u64 && taken_locked.segs[0].off == 42_u64

  puts "REPRO_TAKE_FIELD_OK:#{sum}:#{taken_locked.segs[0].off}"
  0
end
"##,
    )
    .unwrap();

    // 1. `dm run` (-O0) with DM_ALLOC_DEBUG=1
    let run_o0 = Command::new(&dm)
        .current_dir(&root)
        .env("DM_ALLOC_DEBUG", "1")
        .args(["run", src_path.to_str().unwrap()])
        .output()
        .expect("dm run repro_take_field.dm");
    assert!(
        run_o0.status.success(),
        "dm run (-O0) failed under DM_ALLOC_DEBUG=1:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run_o0.stdout),
        String::from_utf8_lossy(&run_o0.stderr)
    );
    // sum_{i=0..199} (42 + i) = 200*42 + 199*200/2 = 8400 + 19900 = 28300
    assert_eq!(
        String::from_utf8_lossy(&run_o0.stdout).trim(),
        "REPRO_TAKE_FIELD_OK:28300:42"
    );

    // 2. `dm build -O3 --lto full` + run with DM_ALLOC_DEBUG=1
    let bin_o3 = tmp.path().join("repro_take_field_o3");
    let build_o3 = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            "-O3",
            "--lto",
            "full",
            "-o",
            bin_o3.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .expect("dm build -O3 --lto full");
    assert!(
        build_o3.status.success(),
        "dm build -O3 --lto full failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_o3.stdout),
        String::from_utf8_lossy(&build_o3.stderr)
    );
    let run_o3 = Command::new(&bin_o3)
        .env("DM_ALLOC_DEBUG", "1")
        .output()
        .expect("execute -O3 --lto full binary");
    assert!(
        run_o3.status.success(),
        "-O3 --lto full binary failed under DM_ALLOC_DEBUG=1:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run_o3.stdout),
        String::from_utf8_lossy(&run_o3.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run_o3.stdout).trim(),
        "REPRO_TAKE_FIELD_OK:28300:42"
    );
}

