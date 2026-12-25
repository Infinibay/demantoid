# Program 21: Filesystem, Composable Streaming I/O Traits, Buffered Adapters, ByteBuf & FilePath
#
# Showcases the pre-v1.0 hierarchical I/O stack:
#   - `std.error`: Portable `IoError` & `IoErrorKind` (zero hardcoded OS errno tables)
#   - `std.io`: Composable `Reader`/`Writer`/`Seeker` traits, generic `io.copy!`/`io.read_all!`/
#               `io.read_exact!`/`io.read_to_string!`/`io.write_all!`, `BufReader[R]`, `BufWriter[W]`
#               (RAII auto-flush on Drop), in-memory `Cursor`, and console handles
#   - `std.io.bytes`: Zero-copy `Bytes` utilities + `ByteBuf` (`as_bytes`, BE/LE codecs, varints)
#   - `std.io.path`: Zero-copy `StrView` path views, verified traversal guard `path.is_within_root?`,
#                    and owned `FilePath` (`Printable`, `Equatable`, `Hashable`)
#   - `std.io.fs`: RAII `File` (`Reader` + `Writer` + `Seeker` + `Drop`), `OpenOptions`, `Metadata`,
#                  directory/symlink/walk ops, and RAII `TempFile` & `TempDir`

module StdFsIoBufTest

import std.error
import std.io
import std.io.bytes
import std.io.path
import std.io.fs

# ---------------------------------------------------------------------------
# 1. std.io.bytes: ByteBuf (BE/LE, varints, zero-copy as_bytes) & Bytes utils
# ---------------------------------------------------------------------------

def test_bytes_and_bytebuf
  # Verified kernels
  assert bytes.slice_len(10_u64, 2_u64, 7_u64) == 5_u64
  assert bytes.slice_len(10_u64, 8_u64, 20_u64) == 2_u64
  assert bytes.varint_len_u64(0_u64) == 1_u64
  assert bytes.varint_len_u64(127_u64) == 1_u64
  assert bytes.varint_len_u64(128_u64) == 2_u64
  assert bytes.varint_len_u64(300_u64) == 2_u64
  assert bytes.varint_len_u64(0xFFFFFFFFFFFFFFFF_u64) == 10_u64

  # ByteBuf push & sequential checked reads
  b = ByteBuf.with_capacity(128)
  assert b.empty?
  b.push_u8!(0xAB_u8)
  b.push_be_u16!(0x1234_u16)
  b.push_le_u16!(0x5678_u16)
  b.push_be_u32!(0xDEADBEEF_u32)
  b.push_le_u32!(0x01020304_u32)
  b.push_be_u64!(0x0123456789ABCDEF_u64)
  b.push_le_u64!(0xFEDCBA9876543210_u64)
  b.push_be_i64!(-1234567890123)
  b.push_le_i64!(-42)
  b.push_varint!(0_u64)
  b.push_varint!(300_u64)
  b.push_varint!(0xFFFFFFFFFFFFFFFF_u64)
  b.push_varint_i64!(-1)
  b.push_varint_i64!(1000000)
  b.push_varint_i64!(-9876543210)
  b.push_str!("hello\nworld")

  # Zero-copy Bytes view via ByteBuf.as_bytes
  view = b.as_bytes
  assert view.size == b.size
  assert view.byte_at(0_u64) == 0xAB_u8
  assert bytes.starts_with?(view, view.slice(0_u64, 5_u64))
  assert bytes.ends_with?(view, "world".as_bytes)
  assert bytes.index_of(view, 10_u8).some?
  assert b.get(0).unwrap_or(0_u8) == 0xAB_u8
  assert b.get(-1).none?
  assert b.get(99999).none?

  # Sequential decode via ByteBuf read cursor
  assert b.read_pos == 0
  assert b.peek_u8.unwrap_or(0_u8) == 0xAB_u8
  assert b.read_u8!.unwrap_or(0_u8) == 0xAB_u8
  assert b.read_be_u16!.unwrap_or(0_u16) == 0x1234_u16
  assert b.read_le_u16!.unwrap_or(0_u16) == 0x5678_u16
  assert b.read_be_u32!.unwrap_or(0_u32) == 0xDEADBEEF_u32
  assert b.read_le_u32!.unwrap_or(0_u32) == 0x01020304_u32
  assert b.read_be_u64!.unwrap_or(0_u64) == 0x0123456789ABCDEF_u64
  assert b.read_le_u64!.unwrap_or(0_u64) == 0xFEDCBA9876543210_u64
  assert b.read_be_i64!.unwrap_or(0) == -1234567890123
  assert b.read_le_i64!.unwrap_or(0) == -42

  assert b.read_varint!.unwrap_or(999_u64) == 0_u64
  assert b.read_varint!.unwrap_or(0_u64) == 300_u64
  assert b.read_varint!.unwrap_or(0_u64) == 0xFFFFFFFFFFFFFFFF_u64
  assert b.read_varint_i64!.unwrap_or(0) == -1
  assert b.read_varint_i64!.unwrap_or(0) == 1000000
  assert b.read_varint_i64!.unwrap_or(0) == -9876543210

  assert bytes.eq?(b.unread_bytes, "hello\nworld".as_bytes)
  assert b.read_string!(6).unwrap_or("") == "hello\n"
  assert b.read_string!(5).unwrap_or("") == "world"
  assert b.eof?
  assert b.read_u8!.err?
  match b.read_exact!(1)
    when Err(e) then assert e.unexpected_eof?
    when Ok(_) then assert false
  end

  # Varint overflow error check (10 continuation bytes leaves read_pos untouched)
  bad = ByteBuf.new
  k = 0
  while k < 10
    bad.push_u8!(0xFF_u8)
    k += 1
  end
  assert bad.read_varint!.err?
  assert bad.read_pos == 0

  # Hexdump & equality
  b_copy = ByteBuf.from_bytes(b.as_bytes)
  assert b.equals?(b_copy)
  hd = bytes.hexdump("Demantoid!".as_bytes, 16)
  assert hd.contains?("44 65 6d 61") && hd.contains?("|Demantoid!|")

  b.rewind!
  assert b.read_pos == 0
  b.clear!
  assert b.empty?

  puts "  [OK] std.io.bytes: ByteBuf (BE/LE, varints, zero-copy as_bytes) & Bytes utils"
end

# ---------------------------------------------------------------------------
# 2. std.io.path: Zero-Copy Path Views, Traversal Guard & FilePath
# ---------------------------------------------------------------------------

def test_path
  # Core path operations
  assert path.absolute?("/var/log")
  assert path.relative?("src/main.dm")
  assert path.join("/usr", "bin") == "/usr/bin"
  assert path.join3("/usr", "local", "bin") == "/usr/local/bin"
  assert path.dirname("/a/b/c.txt") == "/a/b"
  assert path.basename("/a/b/c.txt") == "c.txt"
  assert path.extname("/a/b/c.txt") == ".txt"
  assert path.stem("/a/b/c.txt") == "c"
  assert path.with_ext("/a/b/c.txt", "dm") == "/a/b/c.dm"
  assert path.has_ext?("app.DM", "dm")
  assert path.normalize("/a/b/../c/./d") == "/a/c/d"

  # Cross-platform separator helpers
  assert path.separator == "/"
  assert path.is_sep?(47_u8)
  assert path.is_sep?(92_u8)
  assert !path.is_sep?(65_u8)
  assert path.has_windows_drive?("C:\\Users\\demo")
  assert !path.has_windows_drive?("/usr/bin")
  assert path.to_posix("a\\b\\c.txt") == "a/b/c.txt"

  # join_all & split_components
  parts = Array[String].new
  parts.push!("/srv")
  parts.push!("www")
  parts.push!("static")
  parts.push!("index.html")
  assert path.join_all(parts) == "/srv/www/static/index.html"

  comps = path.split_components("/srv/www//static/index.html")
  assert comps.size == 5_u64
  assert comps[0] == "/"
  assert comps[1] == "srv"
  assert comps[4] == "index.html"

  # Verified path.is_within_root? (security traversal guard)
  assert path.is_within_root?("/srv/app", "/srv/app")
  assert path.is_within_root?("/srv/app", "/srv/app/static/logo.png")
  assert path.is_within_root?("/srv/app", "static/./logo.png")
  assert path.is_within_root?("/srv/app", "a/b/../c.txt")
  assert !path.is_within_root?("/srv/app", "/srv/app2/secret")
  assert !path.is_within_root?("/srv/app", "/srv/app/../../etc/passwd")
  assert !path.is_within_root?("/srv/app", "../etc/passwd")
  assert !path.is_within_root?("/srv/app", "..\\..\\etc\\passwd")
  assert !path.is_within_root?("/srv/app", "/etc/passwd")
  assert !path.is_within_root?("", "/srv/app")
  assert !path.is_within_root?("/srv/app", "")

  # relative_to & expand_tilde
  assert path.relative_to("/srv/app", "/srv/app/static/a.js").unwrap_or("") == "static/a.js"
  assert path.relative_to("/srv/app/a/b", "/srv/app/c/d.txt").unwrap_or("") == "../../c/d.txt"
  assert path.relative_to("/srv/app", "/srv/app").unwrap_or("") == "."
  assert path.relative_to("/srv/app", "rel/file").none?
  assert path.expand_tilde("~/docs/readme.md", "/home/alice") == "/home/alice/docs/readme.md"

  # Owned FilePath value type (Printable, Equatable, Hashable)
  fp = FilePath.of("/srv/app").join("assets/../images/logo.png").normalize
  assert fp.absolute? && !fp.relative?
  assert fp.as_str == "/srv/app/images/logo.png"
  assert fp.file_name == "logo.png"
  assert fp.stem == "logo"
  assert fp.ext == ".png"
  assert fp.has_ext?("PNG")
  assert fp.parent.as_str == "/srv/app/images"
  fp_svg = fp.with_ext("svg")
  assert fp_svg.to_s == "/srv/app/images/logo.svg"
  assert fp.equals?(FilePath.of("/srv/app/images/logo.png"))
  assert fp.hash64 == FilePath.of("/srv/app/images/logo.png").hash64
  assert !fp.equals?(fp_svg)

  puts "  [OK] std.io.path: zero-copy views, verified traversal guard & FilePath"
end

# ---------------------------------------------------------------------------
# 3. std.io: Cursor, Reader/Writer/Seeker & Generic io.copy! / io.read_exact!
# ---------------------------------------------------------------------------

def test_cursor_and_generic_io
  assert io.buf_cap_clamp(16) == 64
  assert io.seek_target(0, 0, 10, 4) == 4
  assert io.seek_target(0, 0, 10, 11) == -1
  assert io.seek_target(1, 4, 10, -2) == 2
  assert io.seek_target(2, 4, 10, -3) == 7

  # Cursor implements Reader, Writer, Seeker
  src = Cursor.from_str("0123456789ABCDEF")
  assert src.len == 16 && src.position == 0 && !src.eof?
  head4 = io.read_exact!(mut src, 4) or return
  assert bytes.to_string(head4.as_bytes) == "0123"
  assert src.seek!(SeekFrom::Start(4)).unwrap_or(-1) == 4
  _ = src.write!("XXXX".as_bytes) or return
  assert src.seek!(SeekFrom::Start(0)).unwrap_or(-1) == 0
  assert io.read_to_string!(mut src).unwrap_or("") == "0123XXXX89ABCDEF"
  assert src.eof?
  assert src.seek!(SeekFrom::Start(-1)).err?
  assert src.seek!(SeekFrom::End(1)).err?

  # Generic io.copy! from Cursor -> Cursor
  src.rewind!
  dst = Cursor.new
  copied = io.copy!(mut src, mut dst) or return
  assert copied == 16
  assert dst.to_string == "0123XXXX89ABCDEF"

  # Generic BufReader[Cursor] & BufWriter[Cursor]
  src.rewind!
  br_c = BufReader[Cursor].with_capacity(take src, 64)
  line1_opt = br_c.read_line! or return
  assert line1_opt.unwrap_or("") == "0123XXXX89ABCDEF"
  line2_opt = br_c.read_line! or return
  assert line2_opt.none?

  puts "  [OK] std.io: Cursor, Reader/Writer/Seeker traits, io.copy! & BufReader[Cursor]"
end

# ---------------------------------------------------------------------------
# 4. std.io.fs: File RAII, BufReader[File], BufWriter[File], Dir/Walk/TempDir
# ---------------------------------------------------------------------------

def write_with_early_drop(p: StrView) -> Result[Unit, IoError]
  f = try File.create(p)
  try f.write_all!("RAII-closed-automatically!".as_bytes)
  # No explicit f.close! — impl Drop closes fd deterministically on scope exit
  Ok(Unit)
end

def write_with_bufwriter_autoflush(p: StrView) -> Result[Unit, IoError]
  f = try File.create(p)
  bw = BufWriter[File].new(take f)
  _ = try bw.write_line!("first buffered line")
  _ = try bw.write_line!("second buffered line")
  _ = try bw.write_str!("third line")
  # No explicit bw.flush! — BufWriter[File] Drop flushes buffer & File Drop closes fd!
  Ok(Unit)
end

def test_fs_and_buffered_files
  assert fs.clamp_mode(-5) == 0
  assert fs.clamp_mode(9999) == 4095

  # TempDir workspace auto-cleans on Drop
  ws = TempDir.create("dm_test_p21_") or return
  root = ws.dir_path.to_string
  assert fs.is_dir?(root)

  # --- A. File RAII, OpenOptions, Seek/Tell/Truncate/Flock/Metadata ---
  raii_path = ws.child_path("raii.txt")
  assert write_with_early_drop(raii_path).ok?
  assert fs.read_string(raii_path).unwrap_or("") == "RAII-closed-automatically!"

  rw_path = ws.child_path("rw.bin")
  rw = OpenOptions.new.read(true).write(true).create(true).truncate(true).open(rw_path) or return
  assert rw.lock_exclusive!.ok?
  assert rw.write_str!("0123456789ABCDEF").unwrap_or(-1) == 16
  assert rw.tell!.unwrap_or(-1) == 16
  assert rw.seek!(SeekFrom::Start(4)).unwrap_or(-1) == 4
  assert rw.write_str!("XXXX").unwrap_or(-1) == 4
  assert rw.flush!.ok?
  assert rw.seek!(SeekFrom::Start(0)).unwrap_or(-1) == 0
  assert rw.read_to_string!.unwrap_or("") == "0123XXXX89ABCDEF"

  # Truncate & generic io.read_exact! on File
  assert rw.truncate!(8).ok?
  assert rw.seek!(SeekFrom::Start(0)).unwrap_or(-1) == 0
  exact = io.read_exact!(mut rw, 8) or return
  assert exact.size == 8_u64
  assert exact[4] == 88_u8 # 'X'
  match io.read_exact!(mut rw, 1)
    when Err(e) then assert e.unexpected_eof?
    when Ok(_) then assert false
  end
  meta_rw = rw.metadata or return
  assert meta_rw.is_file? && meta_rw.size == 8
  assert rw.unlock!.ok?
  assert rw.close!.ok?
  assert rw.closed?

  # Portable IoError checks: AlreadyExists & NotFound
  dup = OpenOptions.new.write(true).create_new(true).open(rw_path)
  match dup
    when Err(e) then assert e.already_exists?
    when Ok(_) then assert false
  end

  miss = File.open(ws.child_path("does_not_exist.txt"))
  match miss
    when Err(e) then assert e.not_found?
    when Ok(_) then assert false
  end

  # --- B. Generic BufWriter[File] (RAII auto-flush) & BufReader[File] ---
  buf_path = ws.child_path("buffered.txt")
  assert write_with_bufwriter_autoflush(buf_path).ok?

  f_read = File.open(buf_path) or return
  br = BufReader[File].new(take f_read)
  lines = br.read_all_lines! or return
  assert lines.size == 3_u64
  assert lines[0] == "first buffered line"
  assert lines[1] == "second buffered line"
  assert lines[2] == "third line"

  # --- C. Generic io.copy! directly from Cursor -> File -> Cursor ---
  stream_path = ws.child_path("streamed.bin")
  mem_src = Cursor.from_str("streaming-via-io-copy!")
  f_dst = File.create(stream_path) or return
  assert io.copy!(mut mem_src, mut f_dst).unwrap_or(-1) == 22
  assert f_dst.close!.ok?

  f_src = File.open(stream_path) or return
  mem_dst = Cursor.new
  assert io.copy!(mut f_src, mut mem_dst).unwrap_or(-1) == 22
  assert mem_dst.to_string == "streaming-via-io-copy!"

  # --- D. Binary read_bytes/write_bytes & console flush helpers ---
  bin_path = ws.child_path("binary.dat")
  raw_buf = ByteBuf.new
  raw_buf.push_u8!(0_u8)
  raw_buf.push_u8!(1_u8)
  raw_buf.push_u8!(255_u8)
  raw_buf.push_u8!(42_u8)
  assert fs.write_bytes(bin_path, raw_buf.as_bytes).ok?
  got_bytes = fs.read_bytes(bin_path) or return
  assert bytes.eq?(got_bytes.as_bytes, raw_buf.as_bytes)
  io.stdout_flush!
  io.stderr_flush!
  io.eprint_str("")

  # --- E. Directories, mkdir_all, copy_file, rename, chmod, symlink, realpath, walk ---
  nested = ws.child_path("a/b/c")
  assert fs.mkdir_all(nested, 493_i32).ok?
  assert fs.is_dir?(nested)

  src_file = path.join(nested, "hello.txt")
  assert fs.write_string(src_file, "demantoid-fs-copy-test").ok?
  copied_file = ws.child_path("a/copied.txt")
  assert fs.copy_file(src_file, copied_file).unwrap_or(-1) == 22
  assert fs.read_string(copied_file).unwrap_or("") == "demantoid-fs-copy-test"

  moved_file = ws.child_path("a/moved.txt")
  assert fs.rename(copied_file, moved_file).ok?
  assert !fs.exists?(copied_file)
  assert fs.is_file?(moved_file)

  assert fs.chmod(moved_file, 384_i32).ok?
  st_moved = fs.stat(moved_file) or return
  assert st_moved.permissions == 384
  assert !st_moved.readonly?

  link_path = ws.child_path("a/link_to_moved")
  assert fs.symlink(moved_file, link_path).ok?
  assert fs.is_symlink?(link_path)
  assert fs.read_link(link_path).unwrap_or("") == moved_file
  ls_link = fs.lstat(link_path) or return
  assert ls_link.is_symlink?
  st_link = fs.stat(link_path) or return
  assert st_link.is_file?
  rp_link = fs.realpath(link_path) or return
  rp_moved = fs.realpath(moved_file) or return
  assert rp_link == rp_moved

  # Symlink cycle safety: walk must NOT loop!
  cycle_link = path.join(nested, "loop_to_root")
  assert fs.symlink(root, cycle_link).ok?

  a_entries = fs.read_dir(ws.child_path("a")) or return
  assert a_entries.size == 3_u64

  all_walk = fs.walk(ws.child_path("a"), -1) or return
  assert all_walk.size >= 6_u64
  shallow_walk = fs.walk(ws.child_path("a"), 0) or return
  assert shallow_walk.size == 3_u64

  assert fs.remove_dir_all(ws.child_path("a")).ok?
  assert !fs.exists?(ws.child_path("a"))
  assert fs.is_dir?(root)

  # --- F. TempFile & TempDir RAII Auto-Cleanup ---
  saved_tmp_file = ""
  if true
    tf = TempFile.create("dm_raii_file_") or return
    saved_tmp_file = tf.file_path.to_string
    assert fs.is_file?(saved_tmp_file)
    assert tf.write_str!("ephemeral secret").ok?
    assert tf.rewind!.unwrap_or(-1) == 0
    assert tf.read_to_string!.unwrap_or("") == "ephemeral secret"
  end
  assert !fs.exists?(saved_tmp_file)

  saved_tmp_dir = ""
  if true
    td = TempDir.create("dm_raii_dir_") or return
    saved_tmp_dir = td.dir_path.to_string
    assert fs.is_dir?(saved_tmp_dir)
    assert fs.write_string(td.child_path("nested.txt"), "gone soon").ok?
    assert fs.is_file?(td.child_path("nested.txt"))
  end
  assert !fs.exists?(saved_tmp_dir)

  kept_file = ""
  if true
    tfk = TempFile.create("dm_kept_") or return
    kept_file = tfk.file_path.to_string
    assert tfk.write_str!("kept").ok?
    tfk.keep!
  end
  assert fs.is_file?(kept_file)
  assert fs.remove_file(kept_file).ok?
  assert !fs.exists?(kept_file)

  assert ws.cleanup!.ok?
  assert !fs.exists?(root)

  puts "  [OK] std.io.fs: File RAII, BufReader[File]/BufWriter[File], Dir/Walk/Symlink & TempDir"
end

def main -> Int64
  puts "=== Program 21: std.io, std.io.bytes, std.io.path, std.io.fs & std.error ==="
  test_bytes_and_bytebuf
  test_path
  test_cursor_and_generic_io
  test_fs_and_buffered_files
  puts "ALL PROGRAM 21 (FS / IO / BYTES / PATH / ERROR) TESTS PASSED!"
  0
end
