# Program 21: Comprehensive Filesystem, Streaming RAII I/O, Buffered I/O, ByteBuf & Path Suite
#
# Exercises all Domain 1 deliverables:
#   1. `std.buf`: ByteBuf (BE/LE u8/u16/u32/u64/i64, varint u64/i64, reserve, truncate, clear)
#                 + ByteCursor (checked Option/Result reads, seek Start/Current/End, peek, EOF/overflow errors)
#   2. `std.path`: v0.1 backwards compatibility + `path_join_all`, `path_split_components`,
#                  `path_relative_to`, cross-platform separator helpers, verified `path_is_within_root?`
#   3. `std.io`: v0.1 backwards compatibility + `read_bytes`/`write_bytes`, `eprint_str`,
#                `stdout_flush!`, `stderr_flush!`
#   4. `std.fs`: RAII `File` (`open`, `create`, `open_with`, `read!`, `read_exact!`, `read_to_string!`,
#                `write_all!`, `seek!`, `tell!`, `flush!`, `truncate!`, `flock`, `metadata`, `impl Drop`),
#                `BufReader` (`read_line!`, `read_until!`, `read_all_lines!`),
#                `BufWriter` (`write_str!`, `write_line!`, RAII auto-flush on Drop!),
#                `fs_mkdir`/`fs_mkdir_all`/`fs_rmdir`/`fs_remove_dir_all`/`fs_rename`/`fs_copy`,
#                `fs_symlink`/`fs_read_link`/`fs_stat`/`fs_lstat`/`fs_chmod`/`fs_canonicalize`,
#                `fs_read_dir`/`fs_walk_dir` (including symlink cycle safety & max_depth),
#                RAII `TempFile` & `TempDir` auto-cleanup on scope exit + `keep!`.

module StdFsIoBufTest

import std.buf
import std.path
import std.io
import std.fs

# ---------------------------------------------------------------------------
# 1. std.buf: ByteBuf & ByteCursor + Verified Kernels
# ---------------------------------------------------------------------------

def test_buf
  # Verified kernels
  assert buf_can_read?(0, 10, 10)
  assert !buf_can_read?(5, 10, 6)
  assert buf_remaining(3, 10) == 7
  assert buf_clamp_read(8, 10, 5) == 2
  assert buf_seek_target(0, 0, 10, 4) == 4
  assert buf_seek_target(0, 0, 10, 11) == -1
  assert buf_seek_target(1, 4, 10, -2) == 2
  assert buf_seek_target(2, 4, 10, -3) == 7
  assert buf_varint_len_u64(0_u64) == 1_u64
  assert buf_varint_len_u64(127_u64) == 1_u64
  assert buf_varint_len_u64(128_u64) == 2_u64
  assert buf_varint_len_u64(300_u64) == 2_u64
  assert buf_varint_len_u64(0xFFFFFFFFFFFFFFFF_u64) == 10_u64

  # ByteBuf push & random-access reads
  b = ByteBuf.new
  assert b.empty?
  b.reserve!(64)
  assert b.capacity >= 64

  b.push_u8!(0xAB_u8)
  b.push_be_u16!(0x1234_u16)
  b.push_le_u16!(0x5678_u16)
  b.push_be_u32!(0xDEADBEEF_u32)
  b.push_le_u32!(0x01020304_u32)
  b.push_be_u64!(0x0123456789ABCDEF_u64)
  b.push_le_u64!(0xFEDCBA9876543210_u64)
  b.push_be_i64!(-1234567890123)
  b.push_le_i64!(-42)
  b.push_varint_u64!(0_u64)
  b.push_varint_u64!(300_u64)
  b.push_varint_u64!(0xFFFFFFFFFFFFFFFF_u64)
  b.push_varint_i64!(-1)
  b.push_varint_i64!(1000000)
  b.push_varint_i64!(-9876543210)
  b.push_str!("hello\nworld")

  assert b.get(0).unwrap == 0xAB_u8
  assert b.get(-1).none?
  assert b.get(99999).none?
  assert b.read_be_u16(1).unwrap == 0x1234_u16
  assert b.read_le_u16(3).unwrap == 0x5678_u16
  assert b.read_be_u32(5).unwrap == 0xDEADBEEF_u32
  assert b.read_le_u32(9).unwrap == 0x01020304_u32
  assert b.read_be_u64(13).unwrap == 0x0123456789ABCDEF_u64
  assert b.read_le_u64(21).unwrap == 0xFEDCBA9876543210_u64
  assert b.read_be_i64(29).unwrap == -1234567890123
  assert b.read_le_i64(37).unwrap == -42

  # ByteCursor sequential decode + peek + seek
  cur = b.cursor
  assert cur.pos == 0
  assert cur.peek_u8.unwrap == 0xAB_u8
  assert cur.peek_at(1).unwrap == 0x12_u8
  assert cur.read_u8!.unwrap == 0xAB_u8
  assert cur.read_be_u16!.unwrap == 0x1234_u16
  assert cur.read_le_u16!.unwrap == 0x5678_u16
  assert cur.read_be_u32!.unwrap == 0xDEADBEEF_u32
  assert cur.read_le_u32!.unwrap == 0x01020304_u32
  assert cur.read_be_u64!.unwrap == 0x0123456789ABCDEF_u64
  assert cur.read_le_u64!.unwrap == 0xFEDCBA9876543210_u64
  assert cur.read_be_i64!.unwrap == -1234567890123
  assert cur.read_le_i64!.unwrap == -42

  assert cur.read_varint_u64!.unwrap == 0_u64
  assert cur.read_varint_u64!.unwrap == 300_u64
  assert cur.read_varint_u64!.unwrap == 0xFFFFFFFFFFFFFFFF_u64
  assert cur.read_varint_i64!.unwrap == -1
  assert cur.read_varint_i64!.unwrap == 1000000
  assert cur.read_varint_i64!.unwrap == -9876543210

  line1_buf = cur.read_until!(10_u8).unwrap
  assert line1_buf.to_string == "hello\n"
  rest_str = cur.read_string!(5).unwrap
  assert rest_str == "world"
  assert cur.eof?
  assert cur.read_u8!.none?
  assert cur.read_exact!(1).err?

  # Seek checks
  assert cur.seek!(BufSeekFrom::Start(5)).unwrap == 5
  assert cur.read_be_u32!.unwrap == 0xDEADBEEF_u32
  assert cur.seek!(BufSeekFrom::End(-5)).unwrap == b.len - 5
  assert cur.read_string!(5).unwrap == "world"
  assert cur.seek!(BufSeekFrom::Start(-1)).err?
  assert cur.seek!(BufSeekFrom::End(1)).err?

  # Varint overflow error check (10 continuation bytes)
  bad = ByteBuf.new
  k = 0
  while k < 10
    bad.push_u8!(0xFF_u8)
    k += 1
  end
  bad_cur = bad.cursor
  assert bad_cur.read_varint_u64!.err?
  assert bad_cur.pos == 0

  # Truncate & clear
  b.truncate!(5)
  assert b.len == 5
  b.clear!
  assert b.empty?

  print_kv("std.buf", "PASS")
end

# ---------------------------------------------------------------------------
# 2. std.path: Backwards-Compat + Traversal Guard + Relative/Split/JoinAll
# ---------------------------------------------------------------------------

def test_path
  # Existing API backwards compatibility
  assert path_absolute?("/var/log")
  assert path_relative?("src/main.dm")
  assert path_join("/usr", "bin") == "/usr/bin"
  assert path_join3("/usr", "local", "bin") == "/usr/local/bin"
  assert path_dirname("/a/b/c.txt") == "/a/b"
  assert path_basename("/a/b/c.txt") == "c.txt"
  assert path_extname("/a/b/c.txt") == ".txt"
  assert path_stem("/a/b/c.txt") == "c"
  assert path_with_ext("/a/b/c.txt", "dm") == "/a/b/c.dm"
  assert path_has_ext?("app.DM", "dm")
  assert path_normalize("/a/b/../c/./d") == "/a/c/d"

  # Cross-platform separator helpers
  assert path_separator == "/"
  assert path_is_sep?(47_u8)
  assert path_is_sep?(92_u8)
  assert !path_is_sep?(65_u8)
  assert path_has_windows_drive?("C:\\Users\\demo")
  assert !path_has_windows_drive?("/usr/bin")
  assert path_to_posix("a\\b\\c.txt") == "a/b/c.txt"

  # path_join_all
  parts = Array[String].new
  parts.push!("/srv")
  parts.push!("www")
  parts.push!("static")
  parts.push!("index.html")
  assert path_join_all(parts) == "/srv/www/static/index.html"

  # path_split_components
  comps = path_split_components("/srv/www//static/index.html")
  assert comps.size == 5_u64
  assert comps[0] == "/"
  assert comps[1] == "srv"
  assert comps[4] == "index.html"

  # Verified path_is_within_root? (security traversal guard)
  assert path_is_within_root?("/srv/app", "/srv/app")
  assert path_is_within_root?("/srv/app", "/srv/app/static/logo.png")
  assert path_is_within_root?("/srv/app", "static/./logo.png")
  assert path_is_within_root?("/srv/app", "a/b/../c.txt")
  # Must reject sibling prefix confusion & traversal attacks!
  assert !path_is_within_root?("/srv/app", "/srv/app2/secret")
  assert !path_is_within_root?("/srv/app", "/srv/app/../../etc/passwd")
  assert !path_is_within_root?("/srv/app", "../etc/passwd")
  assert !path_is_within_root?("/srv/app", "..\\..\\etc\\passwd")
  assert !path_is_within_root?("/srv/app", "/etc/passwd")
  assert !path_is_within_root?("", "/srv/app")
  assert !path_is_within_root?("/srv/app", "")

  # path_relative_to
  assert path_relative_to("/srv/app", "/srv/app/static/a.js").unwrap == "static/a.js"
  assert path_relative_to("/srv/app/a/b", "/srv/app/c/d.txt").unwrap == "../../c/d.txt"
  assert path_relative_to("/srv/app", "/srv/app").unwrap == "."
  assert path_relative_to("/srv/app", "rel/file").none?
  assert path_expand_tilde("~/docs/readme.md", "/home/alice") == "/home/alice/docs/readme.md"

  print_kv("std.path", "PASS")
end

# ---------------------------------------------------------------------------
# 3. std.fs & std.io: File RAII, BufReader/BufWriter, Dir/Walk/Symlink/Temp
# ---------------------------------------------------------------------------

def write_with_early_drop(path: Str) -> Result[Bool, IoError]
  f = try File.create(path)
  _ = try f.write_all_str!("RAII-closed-automatically!")
  # No explicit f.close! — impl Drop closes fd deterministically on return
  Ok(true)
end

def write_with_bufwriter_autoflush(path: Str) -> Result[Bool, IoError]
  bw = try BufWriter.create(path)
  _ = try bw.write_line!("first buffered line")
  _ = try bw.write_line!("second buffered line")
  _ = try bw.write_str!("third line")
  # No explicit bw.flush! or bw.close! — impl Drop flushes & closes on scope exit!
  Ok(true)
end

def test_fs_and_io
  # Verified mode/flag/capacity/depth kernels
  assert fs_mode_valid?(420)
  assert !fs_mode_valid?(5000)
  assert fs_clamp_mode(-5) == 0
  assert fs_clamp_mode(9999) == 4095
  assert fs_open_flags_valid?(1)
  assert !fs_open_flags_valid?(0)
  assert fs_buf_cap_clamp(16) == 64
  assert fs_walk_depth_allowed?(5, -1)
  assert !fs_walk_depth_allowed?(3, 2)

  # Create a TempDir workspace that auto-cleans everything at the end of this function
  ws = TempDir.create("dm_test_fs_").unwrap
  root = ws.dir_path.to_string
  assert fs_is_dir?(root)

  # --- A. File RAII, OpenOptions, Seek/Tell/Truncate/Flock/Metadata ---
  raii_path = ws.child_path("raii.txt")
  assert write_with_early_drop(raii_path).ok?
  assert read_text(raii_path) == "RAII-closed-automatically!"

  rw_path = ws.child_path("rw.bin")
  rw = OpenOptions.new.read(true).write(true).create(true).truncate(true).open(rw_path).unwrap
  assert rw.lock_exclusive!.ok?
  assert rw.write_all_str!("0123456789ABCDEF").unwrap == 16
  assert rw.tell!.unwrap == 16
  assert rw.seek!(SeekFrom::Start(4)).unwrap == 4
  assert rw.write_all_str!("XXXX").unwrap == 4
  assert rw.flush!.ok?
  assert rw.seek!(SeekFrom::Start(0)).unwrap == 0
  assert rw.read_to_string!.unwrap == "0123XXXX89ABCDEF"

  # Truncate & read_exact!
  assert rw.truncate!(8).ok?
  assert rw.seek!(SeekFrom::Start(0)).unwrap == 0
  exact = rw.read_exact!(8).unwrap
  assert exact.size == 8_u64
  assert exact[4] == 88_u8 # 'X'
  assert rw.read_exact!(1).err? # UnexpectedEof
  meta_rw = rw.metadata.unwrap
  assert meta_rw.is_file?
  assert meta_rw.size == 8
  assert rw.unlock!.ok?
  assert rw.close!.ok?
  assert rw.closed?

  # create_new must fail with AlreadyExists on existing file
  dup = OpenOptions.new.write(true).create_new(true).open(rw_path)
  assert dup.err?
  match dup
    when Err(e) then assert e.is_already_exists?
    when Ok(_) then assert false
  end

  # Missing file returns NotFound
  miss = File.open(ws.child_path("does_not_exist.txt"))
  assert miss.err?
  match miss
    when Err(e) then assert e.is_not_found?
    when Ok(_) then assert false
  end

  # --- B. BufWriter (auto-flush on Drop!) & BufReader ---
  buf_path = ws.child_path("buffered.txt")
  assert write_with_bufwriter_autoflush(buf_path).ok?

  br = BufReader.open(buf_path).unwrap
  lines = br.read_all_lines!.unwrap
  assert lines.size == 3_u64
  assert lines[0] == "first buffered line"
  assert lines[1] == "second buffered line"
  assert lines[2] == "third line"
  assert br.close!.ok?

  # --- C. std.io binary read_bytes / write_bytes / flush / eprint_str ---
  bin_path = ws.child_path("binary.dat")
  raw_buf = ByteBuf.new
  raw_buf.push_u8!(0_u8)
  raw_buf.push_u8!(1_u8)
  raw_buf.push_u8!(255_u8)
  raw_buf.push_u8!(42_u8)
  raw_str = raw_buf.to_string
  assert write_bytes(bin_path, raw_str.bytes).ok?
  got_bytes = read_bytes(bin_path).unwrap
  assert got_bytes.size == 4_u64
  assert got_bytes[0] == 0_u8
  assert got_bytes[1] == 1_u8
  assert got_bytes[2] == 255_u8
  assert got_bytes[3] == 42_u8
  stdout_flush!
  stderr_flush!
  eprint_str("")

  # --- D. Directories, mkdir_all, rename, copy, symlink, read_link, stat/lstat, chmod, realpath, walk_dir ---
  nested = ws.child_path("a/b/c")
  assert fs_mkdir_all(nested, 493_i32).ok?
  assert fs_is_dir?(nested)

  src_file = path_join(nested, "hello.txt")
  assert write_text(src_file, "demantoid-fs-copy-test")
  copied_file = ws.child_path("a/copied.txt")
  assert fs_copy(src_file, copied_file).unwrap == 22
  assert read_text(copied_file) == "demantoid-fs-copy-test"

  moved_file = ws.child_path("a/moved.txt")
  assert fs_rename(copied_file, moved_file).ok?
  assert !fs_exists?(copied_file)
  assert fs_is_file?(moved_file)

  # chmod 0600 (384) and verify permissions via stat
  assert fs_chmod(moved_file, 384_i32).ok?
  st_moved = fs_stat(moved_file).unwrap
  assert st_moved.permissions == 384
  assert !st_moved.readonly?

  # Symlink, read_link, lstat vs stat, canonicalize
  link_path = ws.child_path("a/link_to_moved")
  assert fs_symlink(moved_file, link_path).ok?
  assert fs_is_symlink?(link_path)
  assert fs_read_link(link_path).unwrap == moved_file
  lst = fs_lstat(link_path).unwrap
  assert lst.is_symlink?
  fst = fs_stat(link_path).unwrap
  assert fst.is_file?
  canon_link = fs_canonicalize(link_path).unwrap
  canon_real = fs_canonicalize(moved_file).unwrap
  assert canon_link == canon_real

  # Symlink cycle test: symlink pointing back to root directory — walk_dir must NOT loop!
  cycle_link = path_join(nested, "loop_to_root")
  assert fs_symlink(root, cycle_link).ok?

  # read_dir
  a_entries = fs_read_dir(ws.child_path("a")).unwrap
  assert a_entries.size == 3_u64 # b, moved.txt, link_to_moved

  # walk_dir (unlimited & max_depth=0)
  all_walk = fs_walk_dir(ws.child_path("a"), -1).unwrap
  assert all_walk.size >= 6_u64
  shallow_walk = fs_walk_dir(ws.child_path("a"), 0).unwrap
  assert shallow_walk.size == 3_u64

  # fs_remove_dir_all cleans subtree safely without following cycle_link!
  assert fs_remove_dir_all(ws.child_path("a")).ok?
  assert !fs_exists?(ws.child_path("a"))
  assert fs_is_dir?(root) # root still intact!

  # --- E. TempFile & TempDir RAII Auto-Cleanup ---
  saved_tmp_file = ""
  if true
    tf = TempFile.create("dm_raii_file_").unwrap
    saved_tmp_file = tf.file_path.to_string
    assert fs_is_file?(saved_tmp_file)
    assert tf.write_str!("ephemeral secret").unwrap == 16
    assert tf.rewind!.unwrap == 0
    assert tf.read_to_string!.unwrap == "ephemeral secret"
  end
  # TempFile dropped at end of if-block -> file MUST be auto-deleted!
  assert !fs_exists?(saved_tmp_file)

  saved_tmp_dir = ""
  if true
    td = TempDir.create("dm_raii_dir_").unwrap
    saved_tmp_dir = td.dir_path.to_string
    assert fs_is_dir?(saved_tmp_dir)
    assert write_text(td.child_path("nested.txt"), "gone soon")
    assert fs_is_file?(td.child_path("nested.txt"))
  end
  # TempDir dropped at end of if-block -> non-empty dir MUST be auto-deleted!
  assert !fs_exists?(saved_tmp_dir)

  # TempFile.keep! preserves file past Drop
  kept_file = ""
  if true
    tfk = TempFile.create("dm_kept_").unwrap
    kept_file = tfk.file_path.to_string
    _ = tfk.write_str!("kept").unwrap
    tfk.keep!
  end
  assert fs_is_file?(kept_file)
  assert fs_remove_file(kept_file).ok?
  assert !fs_exists?(kept_file)

  # Explicitly verify ws cleanup before exit (also would happen via Drop)
  assert ws.cleanup!.ok?
  assert !fs_exists?(root)

  print_kv("std.io", "PASS")
  print_kv("std.fs", "PASS")
end

def main -> Int64
  puts "=== Program 21: std.buf, std.path, std.io & std.fs Comprehensive Suite ==="
  test_buf
  test_path
  test_fs_and_io
  puts "ALL DOMAIN 1 (FS / IO / PATH / BUF) TESTS PASSED!"
  0
end
