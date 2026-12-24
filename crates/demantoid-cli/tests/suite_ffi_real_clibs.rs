//! Real-world C FFI integration test suite covering all 3 architecture phases
//! against live system C libraries installed on Linux:
//!   1. `libc` (`strlen`, `strerror_r`, `strdup`, `qsort` with `#[extern_c(no_unwind)]`)
//!   2. `libsqlite3.so` (in-memory DB, `sqlite3_exec` error + `sqlite3_free`, `sqlite3_open_v2` error cleanup, `std.data.sqlite`)
//!   3. `libz.so` (`zlib-ng`: `compress2`/`uncompress`, `deflateInit_`/`deflate`/`deflateEnd` with DME `zalloc`/`zfree` + `DmeScopedCTracker` -> 0 leaks)
//!   4. `libzstd.so` (`ZSTD_createCCtx`/`ZSTD_compressCCtx`/`ZSTD_decompress`/`ZSTD_freeCCtx`)
//!   5. `libexpat.so` (`XML_ParserCreate_MM` with DME allocator suite + re-entrant Demantoid element handler callback + 0 leaks)
//!   6. `libcrypto.so` (OpenSSL `EVP_MD_CTX_*` SHA-256 + `BIO_new_mem_buf`/`BIO_read`/`BIO_free`)
//!   7. Adversarial `.so` compiled on the fly with `gcc -shared -fPIC`:
//!      - `dme_owns_ptr` trap on `dm_rt_ffi_free(dme_ptr)` -> `[DME FFI TRAP]`
//!      - `DmeProfile::Debug` (`DM_ALLOC_DEBUG=1`) double-free trap -> `[DME DEBUG TRAP]`
//!      - `sandbox: :process` (`dm_rt_sandbox_run_process_raw`) -> `OK`, `CRASHED` (SIGSEGV), `TIMEOUT` (infinite loop) with parent alive
//!      - Compiler & `dm audit --strict-ffi` negative and positive gates

#![cfg(target_os = "linux")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(tag: &str) -> Self {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "dm_ffi_clibs_{}_{}_{}",
            std::process::id(),
            seq,
            tag
        ));
        fs::create_dir_all(&dir).expect("create unique test temp dir");
        Self { path: dir }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let p = self.file(name);
        fs::write(&p, content).expect("write temp file");
        p
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_dm(args: &[&str]) -> Output {
    Command::new(dm_bin())
        .current_dir(repo_root())
        .args(args)
        .output()
        .expect("failed to execute `dm` binary")
}

fn build_dm(dir: &TestDir, stem: &str, src: &str) -> PathBuf {
    let dm_path = dir.write(&format!("{stem}.dm"), src);
    let bin_path = dir.file(stem);
    let out = run_dm(&[
        "build",
        "-O2",
        "-o",
        bin_path.to_str().unwrap(),
        dm_path.to_str().unwrap(),
    ]);
    assert!(
        out.status.success(),
        "dm build {stem} failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    bin_path
}

fn run_bin(bin: &Path) -> String {
    let out = Command::new(bin)
        .output()
        .unwrap_or_else(|e| panic!("failed to run binary `{}`: {e}", bin.display()));
    assert!(
        out.status.success(),
        "binary `{}` failed (status {}):\nstdout:\n{}\nstderr:\n{}",
        bin.display(),
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn run_bin_raw(bin: &Path, envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(bin);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.output()
        .unwrap_or_else(|e| panic!("failed to run binary `{}`: {e}", bin.display()))
}

// ============================================================================
// 1. Real `libc` (L1 borrows, L2 borrows_mut, L4 returns_owned, L10 qsort cb)
// ============================================================================

#[test]
fn ffi_real_01_libc_strlen_strerror_strdup_qsort() {
    let dir = TestDir::new("libc");
    let src = r#"
module RealLibcTest

import std.prelude
import std.os.ffi

extern_spec("libc", allocator: :libc)
  safe def c_abs(x: Int32) -> Int32 as "abs"
  def c_strlen(borrows s: CStr) -> Size as "strlen"
  def c_strerror_r(errnum: Int32, borrows_mut buf: RawPtr, buflen: Size) -> CStr as "strerror_r"
  def c_strdup(borrows s: CStr) -> returns_owned(allocator: :libc, nullable: true) RawPtr as "strdup"
  def c_free(consumes(allocator: :libc) ptr: RawPtr) as "free"
  def c_qsort(borrows_mut base: RawPtr, nmemb: Size, size: Size, cmp: Fn(RawPtr, RawPtr) -> Int32) as "qsort"
end

extern_spec("dm_rt")
  def dme_owns_ptr(p: RawPtr) -> UInt8 as "dm_rt_dme_owns_ptr"
  def dme_malloc(sz: Size) -> RawPtr as "dm_rt_dme_malloc"
  def dme_free(p: RawPtr) as "dm_rt_dme_free"
end

#[extern_c(no_unwind)]
def cmp_i32(a: RawPtr, b: RawPtr) -> Int32
  trusted(reason: "qsort passes valid pointers to Int32 elements") do
    va = ffi.read_u32(a, 0_u64).to_i32
    vb = ffi.read_u32(b, 0_u64).to_i32
    if va < vb
      -1_i32
    elsif va > vb
      1_i32
    else
      0_i32
    end
  end
end

def main -> Int64
  # safe def callable outside trusted
  a = libc.c_abs(-42_i32)
  puts "abs=#{a}"

  trusted(reason: "real libc strlen, strerror_r, strdup, and qsort integration test") do
    # L1: borrows
    s = "demantoid-libc"
    slen = libc.c_strlen(s.as_cstr)
    puts "strlen=#{slen}"

    # L2: borrows_mut (GNU strerror_r returns CStr pointing to error description)
    err_buf = ffi.alloc(128_u64)
    err_cstr = libc.c_strerror_r(2_i32, err_buf, 128_u64)
    err_str = ffi.from_cstr(err_cstr)
    ffi.free(err_buf)
    puts "strerror_nonempty=#{err_str.size > 0}"

    # L4: strdup (libc-owned) vs DME ownership check
    dup_ptr = libc.c_strdup(s.as_cstr)
    owns_dup = dm_rt.dme_owns_ptr(dup_ptr)
    dup_copy = ffi.from_cstr(dup_ptr)
    libc.c_free(dup_ptr)

    dme_p = dm_rt.dme_malloc(64_u64)
    owns_dme = dm_rt.dme_owns_ptr(dme_p)
    dm_rt.dme_free(dme_p)
    puts "strdup=#{dup_copy} owns_dup=#{owns_dup} owns_dme=#{owns_dme}"

    # L10: qsort with #[extern_c(no_unwind)] Demantoid callback
    arr_buf = ffi.alloc(24_u64)
    ffi.write_u32!(arr_buf, 0_u64, 42_u32)
    ffi.write_u32!(arr_buf, 4_u64, (-7_i32).to_u32)
    ffi.write_u32!(arr_buf, 8_u64, 19_u32)
    ffi.write_u32!(arr_buf, 12_u64, 0_u32)
    ffi.write_u32!(arr_buf, 16_u64, 100_u32)
    ffi.write_u32!(arr_buf, 20_u64, 3_u32)

    libc.c_qsort(arr_buf, 6_u64, 4_u64, cmp_i32)

    v0 = ffi.read_u32(arr_buf, 0_u64).to_i32
    v1 = ffi.read_u32(arr_buf, 4_u64).to_i32
    v2 = ffi.read_u32(arr_buf, 8_u64).to_i32
    v3 = ffi.read_u32(arr_buf, 12_u64).to_i32
    v4 = ffi.read_u32(arr_buf, 16_u64).to_i32
    v5 = ffi.read_u32(arr_buf, 20_u64).to_i32
    ffi.free(arr_buf)
    puts "qsort=#{v0},#{v1},#{v2},#{v3},#{v4},#{v5}"
  end
  0
end
"#;
    let bin = build_dm(&dir, "real_libc", src);
    let out = run_bin(&bin);
    assert!(out.contains("abs=42"), "stdout:\n{out}");
    assert!(out.contains("strlen=14"), "stdout:\n{out}");
    assert!(out.contains("strerror_nonempty=true"), "stdout:\n{out}");
    assert!(
        out.contains("strdup=demantoid-libc owns_dup=0 owns_dme=1"),
        "stdout:\n{out}"
    );
    assert!(out.contains("qsort=-7,0,3,19,42,100"), "stdout:\n{out}");
}

// ============================================================================
// 2. Real `libsqlite3.so` (L3, L5, L7b, L11a, L11b)
// ============================================================================

#[test]
fn ffi_real_02_libsqlite3_crud_and_error_paths() {
    let dir = TestDir::new("sqlite3_raw");
    let src = r#"
module RealSqlite3Test

import std.prelude
import std.os.ffi

extern_spec("sqlite3", link: "sqlite3", allocator: :custom(free: "sqlite3_free"))
  def c_open_v2(borrows filename: CStr, out_owned(non_null, destructor: "sqlite3_close_v2") mut db: RawPtr, flags: Int32, borrows vfs: RawPtr) -> Int32 as "sqlite3_open_v2"
  def c_close_v2(db: RawPtr) -> Int32 as "sqlite3_close_v2"
  def c_exec(borrows db: RawPtr, borrows sql: CStr, cb: RawPtr, arg: RawPtr, out_owned(non_null, destructor: "sqlite3_free") mut errmsg: RawPtr) -> Int32 as "sqlite3_exec"
  def c_free(ptr: RawPtr) as "sqlite3_free"
  def c_prepare_v2(borrows db: RawPtr, borrows sql: CStr, nbyte: Int32, out_owned(on: res == 0, nullable: true, destructor: "sqlite3_finalize") mut stmt: RawPtr, tail: RawPtr) -> Int32 as "sqlite3_prepare_v2"
  def c_step(borrows stmt: RawPtr) -> Int32 as "sqlite3_step"
  def c_column_text(borrows stmt: RawPtr, col: Int32) -> borrows_from(stmt) CStr as "sqlite3_column_text"
  def c_column_int64(borrows stmt: RawPtr, col: Int32) -> Int64 as "sqlite3_column_int64"
  def c_finalize(stmt: RawPtr) -> Int32 as "sqlite3_finalize"
end

def main -> Int64
  trusted(reason: "real libsqlite3 CRUD, sqlite3_exec error path, and sqlite3_open_v2 error handle cleanup") do
    # 1. Open :memory:, create table, insert, query
    db = Ffi.null
    mem = ":memory:"
    rc = sqlite3.c_open_v2(mem.as_cstr, mut db, 6_i32, Ffi.null)
    puts "open_rc=#{rc} db_ok=#{!Ffi.null?(db)}"

    err = Ffi.null
    ddl = "CREATE TABLE items(id INTEGER PRIMARY KEY, name TEXT); INSERT INTO items VALUES (1, 'alpha'), (2, 'beta');"
    erc = sqlite3.c_exec(db, ddl.as_cstr, Ffi.null, Ffi.null, mut err)
    puts "ddl_rc=#{erc}"

    stmt = Ffi.null
    q = "SELECT id, name FROM items ORDER BY id;"
    prc = sqlite3.c_prepare_v2(db, q.as_cstr, -1_i32, mut stmt, Ffi.null)
    puts "prep_rc=#{prc}"

    rows = 0
    while sqlite3.c_step(stmt) == 100_i32
      id = sqlite3.c_column_int64(stmt, 0_i32)
      name = ffi.from_cstr(sqlite3.c_column_text(stmt, 1_i32))
      puts "row=#{id}:#{name}"
      rows = rows + 1
    end
    sqlite3.c_finalize(stmt)
    puts "rows=#{rows}"

    # 2. L11b: sqlite3_exec with invalid SQL -> err_ptr allocated by sqlite3_malloc, freed via sqlite3_free
    bad_err = Ffi.null
    bad_sql = "SELECT * FROM nonexistent_table_dm_999;"
    brc = sqlite3.c_exec(db, bad_sql.as_cstr, Ffi.null, Ffi.null, mut bad_err)
    has_err = !Ffi.null?(bad_err)
    err_txt = if has_err then ffi.from_cstr(bad_err) else "" end
    if has_err
      sqlite3.c_free(bad_err)
    end
    puts "bad_sql_rc_nz=#{brc != 0_i32} has_err=#{has_err} err_has_table=#{err_txt.contains?("no such table")}"

    sqlite3.c_close_v2(db)

    # 3. L11b: sqlite3_open_v2 on nonexistent directory -> rc != 0 AND out_db != NULL, must close cleanly
    bad_db = Ffi.null
    bad_path = "/nonexistent_dir_dm_ffi_test_999/db.sqlite"
    orc = sqlite3.c_open_v2(bad_path.as_cstr, mut bad_db, 2_i32, Ffi.null)
    bad_db_nonnull = !Ffi.null?(bad_db)
    if bad_db_nonnull
      sqlite3.c_close_v2(bad_db)
    end
    puts "bad_open_rc_nz=#{orc != 0_i32} bad_db_freed=#{bad_db_nonnull}"
  end
  0
end
"#;
    let bin = build_dm(&dir, "real_sqlite3", src);
    let out = run_bin(&bin);
    assert!(out.contains("open_rc=0 db_ok=true"), "stdout:\n{out}");
    assert!(out.contains("ddl_rc=0"), "stdout:\n{out}");
    assert!(out.contains("prep_rc=0"), "stdout:\n{out}");
    assert!(out.contains("row=1:alpha"), "stdout:\n{out}");
    assert!(out.contains("row=2:beta"), "stdout:\n{out}");
    assert!(out.contains("rows=2"), "stdout:\n{out}");
    assert!(
        out.contains("bad_sql_rc_nz=true has_err=true err_has_table=true"),
        "stdout:\n{out}"
    );
    assert!(
        out.contains("bad_open_rc_nz=true bad_db_freed=true"),
        "stdout:\n{out}"
    );
}

#[test]
fn ffi_real_03_std_data_sqlite_module() {
    let dir = TestDir::new("std_sqlite");
    let src = r#"
module RealStdSqliteTest

import std.prelude
import std.data.sqlite

def main -> Int64
  ver = sqlite.libversion
  puts "ver_ok=#{ver.size > 0}"

  db = match sqlite.SqliteDb.open_memory
    when Ok(d)
      d
    when Err(e)
      puts "open_err=#{e.message}"
      return 1
  end

  match db.exec_batch!("CREATE TABLE kv(k TEXT, v INT); INSERT INTO kv VALUES ('x', 10), ('y', 20);")
    when Ok(_)
      puts "batch_ok=true"
    when Err(e)
      puts "batch_err=#{e.message}"
      return 1
  end

  match db.query_sql!("SELECT k, v FROM kv ORDER BY v;")
    when Ok(rows)
      puts "count=#{rows.size}"
      for r in rows
        k = r.get_text(0).unwrap_or("")
        v = r.get_int(1).unwrap_or(-1)
        puts "kv=#{k}:#{v}"
      end
    when Err(e)
      puts "query_err=#{e.message}"
      return 1
  end

  db.close!
  0
end
"#;
    let bin = build_dm(&dir, "real_std_sqlite", src);
    let out = run_bin(&bin);
    assert!(out.contains("ver_ok=true"), "stdout:\n{out}");
    assert!(out.contains("count=2"), "stdout:\n{out}");
    assert!(out.contains("kv=x:10"), "stdout:\n{out}");
    assert!(out.contains("kv=y:20"), "stdout:\n{out}");
}

// ============================================================================
// 3. Real `libz.so` (`zlib-ng`: compress2/uncompress + DME zalloc/zfree + tracker)
// ============================================================================

#[test]
fn ffi_real_04_libz_compress_and_dme_hooks_zero_leaks() {
    let dir = TestDir::new("libz");
    let src = r#"
module RealLibzTest

import std.prelude
import std.os.ffi

extern_spec("z", link: "z")
  def c_zlib_version -> borrows_static CStr as "zlibVersion"
  def c_compress_bound(source_len: UInt64) -> UInt64 as "compressBound"
  def c_compress2(borrows_mut dest: RawPtr, borrows_mut dest_len: RawPtr, borrows src: RawPtr, src_len: UInt64, level: Int32) -> Int32 as "compress2"
  def c_uncompress(borrows_mut dest: RawPtr, borrows_mut dest_len: RawPtr, borrows src: RawPtr, src_len: UInt64) -> Int32 as "uncompress"
  def c_deflate_init(borrows_mut strm: RawPtr, level: Int32, borrows version: CStr, stream_size: Int32) -> Int32 as "deflateInit_"
  def c_deflate(borrows_mut strm: RawPtr, flush: Int32) -> Int32 as "deflate"
  def c_deflate_end(borrows_mut strm: RawPtr) -> Int32 as "deflateEnd"
end

extern_spec("dm_rt")
  def dme_zalloc(opaque: RawPtr, items: UInt32, size: UInt32) -> RawPtr as "dm_rt_dme_zalloc"
  def dme_zfree(opaque: RawPtr, address: RawPtr) as "dm_rt_dme_zfree"
  def tracker_begin as "dm_rt_dme_tracker_begin"
  def tracker_end -> Int64 as "dm_rt_dme_tracker_end"
  def tracker_live_count -> Int64 as "dm_rt_dme_tracker_live_count"
  def tracker_live_bytes -> Int64 as "dm_rt_dme_tracker_live_bytes"
  def zalloc_fn_to_u64(f: Fn(RawPtr, UInt32, UInt32) -> RawPtr) -> UInt64 as "dm_rt_ffi_ptr_to_u64"
  def zfree_fn_to_u64(f: Fn(RawPtr, RawPtr) -> Unit) -> UInt64 as "dm_rt_ffi_ptr_to_u64"
end

#[extern_c(no_unwind)]
def cb_dme_zalloc(opaque: RawPtr, items: UInt32, size: UInt32) -> RawPtr
  trusted(reason: "forward zlib zalloc to DME") { dm_rt.dme_zalloc(opaque, items, size) }
end

#[extern_c(no_unwind)]
def cb_dme_zfree(opaque: RawPtr, address: RawPtr)
  trusted(reason: "forward zlib zfree to DME") { dm_rt.dme_zfree(opaque, address) }
end

def main -> Int64
  trusted(reason: "real libz compress2/uncompress and deflateInit_ with DME zalloc/zfree tracker") do
    payload = "Demantoid DME + zlib-ng real compression roundtrip! Demantoid DME + zlib-ng real compression roundtrip!"
    plen = payload.size.to_u64

    # Part A: compress2 + uncompress
    bound = z.c_compress_bound(plen)
    comp_buf = ffi.alloc(bound)
    comp_len_slot = ffi.alloc(8_u64)
    ffi.write_u64!(comp_len_slot, 0_u64, bound)
    rc1 = z.c_compress2(comp_buf, comp_len_slot, payload.as_bytes.as_ptr, plen, -1_i32)
    comp_len = ffi.read_u64(comp_len_slot, 0_u64)

    decomp_buf = ffi.alloc(plen + 16_u64)
    decomp_len_slot = ffi.alloc(8_u64)
    ffi.write_u64!(decomp_len_slot, 0_u64, plen + 16_u64)
    rc2 = z.c_uncompress(decomp_buf, decomp_len_slot, comp_buf, comp_len)
    decomp_len = ffi.read_u64(decomp_len_slot, 0_u64)
    decomp_str = ffi.string_from_ptr(decomp_buf, decomp_len)
    puts "partA_rc=#{rc1}:#{rc2} match=#{decomp_str == payload}"

    ffi.free(comp_buf)
    ffi.free(comp_len_slot)
    ffi.free(decomp_buf)
    ffi.free(decomp_len_slot)

    # Part B: deflateInit_/deflate/deflateEnd backed by DME zalloc/zfree + DmeScopedCTracker
    strm = ffi.alloc(112_u64)
    zalloc_addr = dm_rt.zalloc_fn_to_u64(cb_dme_zalloc)
    zfree_addr = dm_rt.zfree_fn_to_u64(cb_dme_zfree)
    # z_stream offsets on Linux x86_64: zalloc=64, zfree=72, opaque=80
    ffi.write_u64!(strm, 64_u64, zalloc_addr)
    ffi.write_u64!(strm, 72_u64, zfree_addr)
    ffi.write_u64!(strm, 80_u64, 0_u64)

    out_cap = bound + 64_u64
    out_buf = ffi.alloc(out_cap)

    dm_rt.tracker_begin
    ver = z.c_zlib_version
    init_rc = z.c_deflate_init(strm, -1_i32, ver, 112_i32)
    live_cnt_mid = dm_rt.tracker_live_count
    live_bytes_mid = dm_rt.tracker_live_bytes

    # next_in=0, avail_in=8, next_out=24, avail_out=32, total_out=40
    in_addr = ffi.ptr_to_u64(payload.as_bytes.as_ptr)
    out_addr = ffi.ptr_to_u64(out_buf)
    ffi.write_u64!(strm, 0_u64, in_addr)
    ffi.write_u32!(strm, 8_u64, plen.to_u32)
    ffi.write_u64!(strm, 24_u64, out_addr)
    ffi.write_u32!(strm, 32_u64, out_cap.to_u32)

    def_rc = z.c_deflate(strm, 4_i32) # Z_FINISH=4 -> Z_STREAM_END=1
    total_out = ffi.read_u64(strm, 40_u64)
    end_rc = z.c_deflate_end(strm)
    end_live_cnt = dm_rt.tracker_end
    end_live_bytes = dm_rt.tracker_live_bytes

    # Verify the DME-backed deflate stream decompresses identically
    ver_buf = ffi.alloc(plen + 16_u64)
    ver_len_slot = ffi.alloc(8_u64)
    ffi.write_u64!(ver_len_slot, 0_u64, plen + 16_u64)
    urc = z.c_uncompress(ver_buf, ver_len_slot, out_buf, total_out)
    ver_len = ffi.read_u64(ver_len_slot, 0_u64)
    ver_str = ffi.string_from_ptr(ver_buf, ver_len)

    puts "partB_rc=#{init_rc}:#{def_rc}:#{end_rc} mid_alloc=#{live_cnt_mid > 0 && live_bytes_mid > 0} end_live=#{end_live_cnt}:#{end_live_bytes} roundtrip=#{urc == 0_i32 && ver_str == payload}"

    ffi.free(ver_buf)
    ffi.free(ver_len_slot)
    ffi.free(out_buf)
    ffi.free(strm)
  end
  0
end
"#;
    let bin = build_dm(&dir, "real_libz", src);
    let out = run_bin(&bin);
    assert!(out.contains("partA_rc=0:0 match=true"), "stdout:\n{out}");
    assert!(
        out.contains("partB_rc=0:1:0 mid_alloc=true end_live=0:0 roundtrip=true"),
        "stdout:\n{out}"
    );
}

// ============================================================================
// 4. Real `libzstd.so` (L1, L2, L5)
// ============================================================================

#[test]
fn ffi_real_05_libzstd_cctx_roundtrip() {
    let dir = TestDir::new("libzstd");
    let src = r#"
module RealLibzstdTest

import std.prelude
import std.os.ffi

extern_spec("zstd", link: "zstd")
  def create_cctx -> returns_owned(destructor: "ZSTD_freeCCtx", nullable: true) RawPtr as "ZSTD_createCCtx"
  def free_cctx(consumes cctx: RawPtr) -> Size as "ZSTD_freeCCtx"
  def compress_bound(src_size: Size) -> Size as "ZSTD_compressBound"
  def compress_cctx(borrows cctx: RawPtr, borrows_mut dst: RawPtr, dst_cap: Size, borrows src: RawPtr, src_size: Size, level: Int32) -> Size as "ZSTD_compressCCtx"
  def decompress(borrows_mut dst: RawPtr, dst_cap: Size, borrows src: RawPtr, comp_size: Size) -> Size as "ZSTD_decompress"
  def is_error(code: Size) -> UInt32 as "ZSTD_isError"
end

def main -> Int64
  trusted(reason: "real libzstd ZSTD_createCCtx/compressCCtx/decompress/freeCCtx roundtrip") do
    payload = "Zstandard 1.6 real FFI payload repeated Zstandard 1.6 real FFI payload repeated!"
    plen = payload.size.to_u64

    cctx = zstd.create_cctx
    bound = zstd.compress_bound(plen)
    comp_buf = ffi.alloc(bound)
    csize = zstd.compress_cctx(cctx, comp_buf, bound, payload.as_bytes.as_ptr, plen, 3_i32)
    cerr = zstd.is_error(csize)

    decomp_buf = ffi.alloc(plen + 16_u64)
    dsize = zstd.decompress(decomp_buf, plen + 16_u64, comp_buf, csize)
    derr = zstd.is_error(dsize)
    out_str = ffi.string_from_ptr(decomp_buf, dsize)

    _ = zstd.free_cctx(cctx)
    ffi.free(comp_buf)
    ffi.free(decomp_buf)

    puts "zstd_err=#{cerr}:#{derr} len_ok=#{dsize == plen} match=#{out_str == payload}"
  end
  0
end
"#;
    let bin = build_dm(&dir, "real_libzstd", src);
    let out = run_bin(&bin);
    assert!(
        out.contains("zstd_err=0:0 len_ok=true match=true"),
        "stdout:\n{out}"
    );
}

// ============================================================================
// 5. Real `libexpat.so` (L9 DME Memory Suite + L10 Re-entrant Callback + 0 leaks)
// ============================================================================

#[test]
fn ffi_real_06_libexpat_dme_allocator_and_reentrant_callback() {
    let dir = TestDir::new("libexpat");
    let src = r#"
module RealLibexpatTest

import std.prelude
import std.os.ffi

extern_spec("expat", link: "expat")
  def parser_create_mm(borrows encoding: RawPtr, borrows memsuite: RawPtr, borrows sep: RawPtr) -> returns_owned(destructor: "XML_ParserFree", nullable: true) RawPtr as "XML_ParserCreate_MM"
  def set_user_data(borrows parser: RawPtr, user_data: RawPtr) as "XML_SetUserData"
  def set_element_handler(borrows parser: RawPtr, start_cb: Fn(RawPtr, CStr, RawPtr) -> Unit, end_cb: Fn(RawPtr, CStr) -> Unit) as "XML_SetElementHandler"
  def parse(borrows parser: RawPtr, borrows s: RawPtr, len: Int32, is_final: Int32) -> Int32 as "XML_Parse"
  def parser_free(consumes parser: RawPtr) as "XML_ParserFree"
end

extern_spec("dm_rt")
  def dme_malloc(sz: Size) -> RawPtr as "dm_rt_dme_malloc"
  def dme_realloc(p: RawPtr, sz: Size) -> RawPtr as "dm_rt_dme_realloc"
  def dme_free(p: RawPtr) as "dm_rt_dme_free"
  def tracker_begin as "dm_rt_dme_tracker_begin"
  def tracker_end -> Int64 as "dm_rt_dme_tracker_end"
  def tracker_live_count -> Int64 as "dm_rt_dme_tracker_live_count"
  def tracker_live_bytes -> Int64 as "dm_rt_dme_tracker_live_bytes"
  def malloc_fn_to_u64(f: Fn(Size) -> RawPtr) -> UInt64 as "dm_rt_ffi_ptr_to_u64"
  def realloc_fn_to_u64(f: Fn(RawPtr, Size) -> RawPtr) -> UInt64 as "dm_rt_ffi_ptr_to_u64"
  def free_fn_to_u64(f: Fn(RawPtr) -> Unit) -> UInt64 as "dm_rt_ffi_ptr_to_u64"
end

#[extern_c(no_unwind)]
def cb_dme_malloc(sz: Size) -> RawPtr
  trusted(reason: "expat malloc via DME") { dm_rt.dme_malloc(sz) }
end

#[extern_c(no_unwind)]
def cb_dme_realloc(p: RawPtr, sz: Size) -> RawPtr
  trusted(reason: "expat realloc via DME") { dm_rt.dme_realloc(p, sz) }
end

#[extern_c(no_unwind)]
def cb_dme_free(p: RawPtr)
  trusted(reason: "expat free via DME") { dm_rt.dme_free(p) }
end

#[extern_c(no_unwind)]
def on_start_elem(user_data: RawPtr, name: CStr, atts: RawPtr)
  _ = atts
  trusted(reason: "expat start element callback increments counter and reads tag name in DME") do
    tag = ffi.from_cstr(name)
    if tag.size > 0
      cur = ffi.read_u64(user_data, 0_u64)
      ffi.write_u64!(user_data, 0_u64, cur + 1_u64)
    end
  end
end

#[extern_c(no_unwind)]
def on_end_elem(user_data: RawPtr, name: CStr)
  _ = name
  trusted(reason: "expat end element callback increments counter") do
    cur = ffi.read_u64(user_data, 8_u64)
    ffi.write_u64!(user_data, 8_u64, cur + 1_u64)
  end
end

def main -> Int64
  trusted(reason: "real libexpat XML_ParserCreate_MM with DME allocator suite and re-entrant callbacks") do
    # XML_Memory_Handling_Suite (24 bytes): malloc_fcn=0, realloc_fcn=8, free_fcn=16
    suite = ffi.alloc(24_u64)
    ffi.write_u64!(suite, 0_u64, dm_rt.malloc_fn_to_u64(cb_dme_malloc))
    ffi.write_u64!(suite, 8_u64, dm_rt.realloc_fn_to_u64(cb_dme_realloc))
    ffi.write_u64!(suite, 16_u64, dm_rt.free_fn_to_u64(cb_dme_free))

    counters = ffi.alloc(16_u64)
    xml = "<root><item>alpha</item><item>beta</item><leaf/></root>"

    dm_rt.tracker_begin
    parser = expat.parser_create_mm(Ffi.null, suite, Ffi.null)
    mid_cnt = dm_rt.tracker_live_count
    mid_bytes = dm_rt.tracker_live_bytes

    expat.set_user_data(parser, counters)
    expat.set_element_handler(parser, on_start_elem, on_end_elem)
    prc = expat.parse(parser, xml.as_bytes.as_ptr, xml.size.to_i32, 1_i32)
    expat.parser_free(parser)

    end_cnt = dm_rt.tracker_end
    end_bytes = dm_rt.tracker_live_bytes

    starts = ffi.read_u64(counters, 0_u64)
    ends = ffi.read_u64(counters, 8_u64)

    ffi.free(counters)
    ffi.free(suite)

    puts "expat_rc=#{prc} elems=#{starts}:#{ends} mid_alloc=#{mid_cnt > 0 && mid_bytes > 0} end_live=#{end_cnt}:#{end_bytes}"
  end
  0
end
"#;
    let bin = build_dm(&dir, "real_libexpat", src);
    let out = run_bin(&bin);
    assert!(
        out.contains("expat_rc=1 elems=4:4 mid_alloc=true end_live=0:0"),
        "stdout:\n{out}"
    );
}

// ============================================================================
// 6. Real `libcrypto.so` (OpenSSL EVP SHA-256 + BIO_new_mem_buf)
// ============================================================================

#[test]
fn ffi_real_07_libcrypto_openssl_sha256_and_bio() {
    let dir = TestDir::new("libcrypto");
    let src = r##"
module RealLibcryptoTest

import std.prelude
import std.os.ffi

extern_spec("crypto", link: "crypto")
  def evp_md_ctx_new -> returns_owned(destructor: "EVP_MD_CTX_free", nullable: true) RawPtr as "EVP_MD_CTX_new"
  def evp_md_ctx_free(consumes ctx: RawPtr) as "EVP_MD_CTX_free"
  def evp_sha256 -> borrows_static RawPtr as "EVP_sha256"
  def evp_digest_init_ex(borrows ctx: RawPtr, borrows md: RawPtr, impl_p: RawPtr) -> Int32 as "EVP_DigestInit_ex"
  def evp_digest_update(borrows ctx: RawPtr, borrows data: RawPtr, cnt: Size) -> Int32 as "EVP_DigestUpdate"
  def evp_digest_final_ex(borrows ctx: RawPtr, borrows_mut md_out: RawPtr, borrows_mut s_out: RawPtr) -> Int32 as "EVP_DigestFinal_ex"
  def bio_new_mem_buf(borrows buf: RawPtr, len: Int32) -> returns_owned(destructor: "BIO_free", nullable: true) RawPtr as "BIO_new_mem_buf"
  def bio_read(borrows bio: RawPtr, borrows_mut out: RawPtr, outl: Int32) -> Int32 as "BIO_read"
  def bio_free(consumes bio: RawPtr) -> Int32 as "BIO_free"
end

def hex_nibble(n: UInt8) -> String
  if n == 0_u8 then "0"
  elsif n == 1_u8 then "1"
  elsif n == 2_u8 then "2"
  elsif n == 3_u8 then "3"
  elsif n == 4_u8 then "4"
  elsif n == 5_u8 then "5"
  elsif n == 6_u8 then "6"
  elsif n == 7_u8 then "7"
  elsif n == 8_u8 then "8"
  elsif n == 9_u8 then "9"
  elsif n == 10_u8 then "a"
  elsif n == 11_u8 then "b"
  elsif n == 12_u8 then "c"
  elsif n == 13_u8 then "d"
  elsif n == 14_u8 then "e"
  else "f"
  end
end

def main -> Int64
  trusted(reason: "real OpenSSL libcrypto EVP SHA-256 and BIO_new_mem_buf") do
    msg = "demantoid-ffi-test"
    ctx = crypto.evp_md_ctx_new
    md = crypto.evp_sha256
    r1 = crypto.evp_digest_init_ex(ctx, md, Ffi.null)
    r2 = crypto.evp_digest_update(ctx, msg.as_bytes.as_ptr, msg.size.to_u64)

    out_buf = ffi.alloc(64_u64)
    out_len_slot = ffi.alloc(4_u64)
    r3 = crypto.evp_digest_final_ex(ctx, out_buf, out_len_slot)
    out_len = ffi.read_u32(out_len_slot, 0_u64)

    hex = ""
    i = 0_u64
    while i < out_len.to_u64
      b = ffi.read_u8(out_buf, i)
      hi = (b >> 4_u8) & 15_u8
      lo = b & 15_u8
      hex = "#{hex}#{hex_nibble(hi)}#{hex_nibble(lo)}"
      i = i + 1_u64
    end

    crypto.evp_md_ctx_free(ctx)
    ffi.free(out_buf)
    ffi.free(out_len_slot)
    puts "sha256_rc=#{r1}:#{r2}:#{r3} len=#{out_len} hex=#{hex}"

    # BIO_new_mem_buf / BIO_read / BIO_free (L3 pinned borrow while BIO is alive)
    bio_src = "hello-openssl-bio"
    bio = crypto.bio_new_mem_buf(bio_src.as_bytes.as_ptr, bio_src.size.to_i32)
    rbuf = ffi.alloc(64_u64)
    nread = crypto.bio_read(bio, rbuf, 64_i32)
    rstr = ffi.string_from_ptr(rbuf, nread.to_u64)
    _ = crypto.bio_free(bio)
    ffi.free(rbuf)
    puts "bio_read=#{nread} str=#{rstr}"
  end
  0
end
"##;
    let bin = build_dm(&dir, "real_libcrypto", src);
    let out = run_bin(&bin);
    assert!(
        out.contains(
            "sha256_rc=1:1:1 len=32 hex=4ee8d7ad4dab0b854ecae2e6e28682f8914f41b33628cfff9aac7f0d8743a18a"
        ),
        "stdout:\n{out}"
    );
    assert!(
        out.contains("bio_read=17 str=hello-openssl-bio"),
        "stdout:\n{out}"
    );
}

// ============================================================================
// 7a. Adversarial runtime trap: `dm_rt_ffi_free(dme_ptr)` -> `[DME FFI TRAP]`
// ============================================================================

#[test]
fn ffi_real_08_trap_libc_free_on_dme_pointer() {
    let dir = TestDir::new("trap_dme_free");
    let src = r#"
module TrapDmeFreeTest

import std.prelude
import std.os.ffi

extern_spec("dm_rt")
  def dme_malloc(sz: Size) -> RawPtr as "dm_rt_dme_malloc"
  def dme_owns_ptr(p: RawPtr) -> UInt8 as "dm_rt_dme_owns_ptr"
end

def main -> Int64
  trusted(reason: "intentional cross-allocator free to verify deterministic DME FFI trap") do
    p = dm_rt.dme_malloc(64_u64)
    puts "owns=#{dm_rt.dme_owns_ptr(p)}"
    ffi.free(p)
  end
  0
end
"#;
    let bin = build_dm(&dir, "trap_dme_free", src);
    let out = run_bin_raw(&bin, &[]);
    assert!(
        !out.status.success(),
        "expected deterministic abort on libc::free(dme_ptr), got success:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("[DME FFI TRAP]"),
        "expected [DME FFI TRAP] in stderr, got:\n{stderr}"
    );
}

// ============================================================================
// 7b. Adversarial runtime trap: `DM_ALLOC_DEBUG=1` double-free -> `[DME DEBUG TRAP]`
// ============================================================================

#[test]
fn ffi_real_09_trap_debug_double_free() {
    let dir = TestDir::new("trap_double_free");
    let src = r#"
module TrapDoubleFreeTest

import std.prelude

extern_spec("dm_rt")
  def dme_malloc(sz: Size) -> RawPtr as "dm_rt_dme_malloc"
  def dme_free(p: RawPtr) as "dm_rt_dme_free"
end

def main -> Int64
  trusted(reason: "intentional DME double-free under DM_ALLOC_DEBUG=1") do
    p = dm_rt.dme_malloc(64_u64)
    dm_rt.dme_free(p)
    dm_rt.dme_free(p)
  end
  0
end
"#;
    let bin = build_dm(&dir, "trap_double_free", src);
    let out = run_bin_raw(&bin, &[("DM_ALLOC_DEBUG", "1")]);
    assert!(
        !out.status.success(),
        "expected deterministic abort on DME double-free under DM_ALLOC_DEBUG=1"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("[DME DEBUG TRAP]") && stderr.contains("double-free"),
        "expected [DME DEBUG TRAP] double-free in stderr, got:\n{stderr}"
    );
}

// ============================================================================
// 7c. Adversarial `.so` via `gcc -shared -fPIC` + `sandbox: :process`
// ============================================================================

#[test]
fn ffi_real_10_process_sandbox_adversarial_so() {
    let dir = TestDir::new("sandbox_so");

    // Compile a real adversarial C shared library with gcc
    let c_src = r#"
#include <stddef.h>
#include <stdint.h>

int adv_compute(const uint8_t *in_ptr, size_t in_len, uint8_t *out_ptr, size_t out_cap, size_t *out_len) {
    size_t n = in_len < out_cap ? in_len : out_cap;
    for (size_t i = 0; i < n; i++) {
        uint8_t c = in_ptr[i];
        if (c >= 'a' && c <= 'z') c = (uint8_t)(c - 'a' + 'A');
        out_ptr[i] = c;
    }
    *out_len = n;
    return 7;
}

int adv_crash(const uint8_t *in_ptr, size_t in_len, uint8_t *out_ptr, size_t out_cap, size_t *out_len) {
    (void)in_ptr; (void)in_len; (void)out_ptr; (void)out_cap; (void)out_len;
    volatile int *bad = (volatile int *)0;
    *bad = 42;
    return 0;
}

int adv_hang(const uint8_t *in_ptr, size_t in_len, uint8_t *out_ptr, size_t out_cap, size_t *out_len) {
    (void)in_ptr; (void)in_len; (void)out_ptr; (void)out_cap; (void)out_len;
    for (;;) {
        __asm__ volatile("" ::: "memory");
    }
    return 0;
}
"#;
    let c_path = dir.write("adv.c", c_src);
    let so_path = dir.file("libadv_sandbox.so");
    let gcc_out = Command::new("gcc")
        .args([
            "-shared",
            "-fPIC",
            "-O2",
            c_path.to_str().unwrap(),
            "-o",
            so_path.to_str().unwrap(),
        ])
        .output()
        .expect("failed to invoke gcc");
    assert!(
        gcc_out.status.success(),
        "gcc failed:\n{}",
        String::from_utf8_lossy(&gcc_out.stderr)
    );

    let so_path_str = so_path.to_str().unwrap().replace('\\', "\\\\");
    let dm_src = format!(
        r#"
module RealProcessSandboxTest

import std.prelude
import std.os.ffi

extern_spec("dl")
  def c_dlopen(borrows filename: CStr, flags: Int32) -> RawPtr as "dlopen"
  def c_dlsym(borrows handle: RawPtr, borrows sym: CStr) -> RawPtr as "dlsym"
  def c_dlclose(handle: RawPtr) -> Int32 as "dlclose"
end

extern_spec("dm_rt", sandbox: :process)
  def run_sandbox(
    worker_ptr: RawPtr,
    in_ptr: RawPtr,
    in_len: Size,
    out_buf: RawPtr,
    out_cap: Size,
    out_len: RawPtr,
    timeout_ms: UInt32,
    mem_limit_mb: UInt32,
    cpu_limit_secs: UInt32,
    worker_rc_out: RawPtr
  ) -> Int32 as "dm_rt_sandbox_run_process_raw"
end

def main -> Int64
  trusted(reason: "load adversarial .so and run compute, SIGSEGV crash, and infinite-loop timeout inside process sandbox") do
    so_path = "{so_path_str}"
    handle = dl.c_dlopen(so_path.as_cstr, 2_i32) # RTLD_NOW = 2
    puts "dlopen_ok=#{{!Ffi.null?(handle)}}"

    fn_compute = dl.c_dlsym(handle, "adv_compute".as_cstr)
    fn_crash = dl.c_dlsym(handle, "adv_crash".as_cstr)
    fn_hang = dl.c_dlsym(handle, "adv_hang".as_cstr)

    out_buf = ffi.alloc(128_u64)
    out_len_slot = ffi.alloc(8_u64)
    rc_slot = ffi.alloc(4_u64)

    # (a) Valid compute -> status=0 (OK), worker_rc=7, output copied to DME
    inp = "hello-sandbox-123"
    st1 = dm_rt.run_sandbox(fn_compute, inp.as_bytes.as_ptr, inp.size.to_u64, out_buf, 128_u64, out_len_slot, 2000_u32, 0_u32, 2_u32, rc_slot)
    olen1 = ffi.read_u64(out_len_slot, 0_u64)
    wrc1 = ffi.read_u32(rc_slot, 0_u64).to_i32
    res_str = ffi.string_from_ptr(out_buf, olen1)
    puts "compute_st=#{{st1}} rc=#{{wrc1}} out=#{{res_str}}"

    # (b) SIGSEGV crash -> status=1 (CRASHED), parent survives with DME intact
    st2 = dm_rt.run_sandbox(fn_crash, inp.as_bytes.as_ptr, inp.size.to_u64, out_buf, 128_u64, out_len_slot, 2000_u32, 0_u32, 2_u32, rc_slot)
    still_alive = "dme-alive-after-crash"
    puts "crash_st=#{{st2}} parent=#{{still_alive}}"

    # (c) Infinite loop -> status=2 (TIMEOUT) after 200ms, parent survives
    st3 = dm_rt.run_sandbox(fn_hang, inp.as_bytes.as_ptr, inp.size.to_u64, out_buf, 128_u64, out_len_slot, 200_u32, 0_u32, 2_u32, rc_slot)
    puts "hang_st=#{{st3}} PARENT_SURVIVED"

    ffi.free(out_buf)
    ffi.free(out_len_slot)
    ffi.free(rc_slot)
    _ = dl.c_dlclose(handle)
  end
  0
end
"#
    );

    let bin = build_dm(&dir, "real_sandbox", &dm_src);
    let out = run_bin(&bin);
    assert!(out.contains("dlopen_ok=true"), "stdout:\n{out}");
    assert!(
        out.contains("compute_st=0 rc=7 out=HELLO-SANDBOX-123"),
        "stdout:\n{out}"
    );
    assert!(
        out.contains("crash_st=1 parent=dme-alive-after-crash"),
        "stdout:\n{out}"
    );
    assert!(out.contains("hang_st=2 PARENT_SURVIVED"), "stdout:\n{out}");
}

// ============================================================================
// 7d. Compiler & `dm audit --strict-ffi` negative and positive gates
// ============================================================================

#[test]
fn ffi_real_11_compiler_trusted_consumes_and_strict_audit_gates() {
    let dir = TestDir::new("compiler_gates");

    // Negative 1: calling extern_spec outside `trusted` must fail `dm check`
    let neg_untrusted = dir.write(
        "neg_untrusted.dm",
        r#"
module NegUntrusted

extern_spec("libc", allocator: :libc)
  def c_strlen(borrows s: CStr) -> Size as "strlen"
end

def main -> Int64
  s = "boom"
  _ = libc.c_strlen(s.as_cstr)
  0
end
"#,
    );
    let out1 = run_dm(&["check", neg_untrusted.to_str().unwrap()]);
    assert!(
        !out1.status.success(),
        "expected dm check to reject extern_spec call outside trusted"
    );

    // Negative 2: using pointer after `consumes` parameter must fail `dm check`
    let neg_consumes = dir.write(
        "neg_consumes.dm",
        r#"
module NegConsumes

extern_spec("libc", allocator: :libc)
  def c_free(consumes(allocator: :libc) p: RawPtr) as "free"
end

def main -> Int64
  trusted(reason: "test double-free rejection via consumes") do
    p = Ffi.null
    libc.c_free(p)
    libc.c_free(p)
  end
  0
end
"#,
    );
    let out2 = run_dm(&["check", neg_consumes.to_str().unwrap()]);
    assert!(
        !out2.status.success(),
        "expected dm check to reject use-after-move on `consumes` parameter"
    );

    // Negative 3: `dm audit --strict-ffi` rejects non-trusted `pub def` exposing RawPtr
    let neg_audit = dir.write(
        "neg_audit.dm",
        r#"
module NegStrictAudit

pub def leaky_raw(p: RawPtr) -> RawPtr
  p
end
"#,
    );
    let out3 = run_dm(&["audit", "--strict-ffi", neg_audit.to_str().unwrap()]);
    assert!(
        !out3.status.success(),
        "expected dm audit --strict-ffi to reject non-trusted pub def exposing RawPtr"
    );

    // Positive: clean module with `safe def`, `pub trusted def`, and `sandbox: :process` passes `--strict-ffi`
    let pos_audit = dir.write(
        "pos_audit.dm",
        r#"
module PosStrictAudit

extern_spec("libc", allocator: :libc)
  safe def c_abs(x: Int32) -> Int32 as "abs"
end

extern_spec("isolated", sandbox: :process)
  def run_worker(x: Int64) -> Int64 as "run_worker"
end

pub trusted def raw_identity(p: RawPtr) -> RawPtr
  p
end

pub def safe_entry(x: Int32) -> Int32
  libc.c_abs(x)
end
"#,
    );
    let out4 = run_dm(&["audit", "--strict-ffi", pos_audit.to_str().unwrap()]);
    assert!(
        out4.status.success(),
        "expected clean module to pass dm audit --strict-ffi:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out4.stdout),
        String::from_utf8_lossy(&out4.stderr)
    );
}
