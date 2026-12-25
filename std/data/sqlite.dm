# Demantoid Standard Library — Production-Grade SQLite3 Driver (Typed SqlValue, PreparedStmt, Transactions & RAII)
# Features:
#   - Distinct `SqlValue` ADT (`Null | Int | Real | Text | Blob`) — SQL NULL is never stringified!
#   - Reusable RAII `PreparedStmt` (`impl Drop` -> `sqlite3_finalize`) with `.bind_*!`, `.step_row!`, `.exec_step!`, `.reset!`
#   - RAII `SqliteDb` (`impl Drop` -> `sqlite3_close`) with `:memory:`, busy timeout, and `begin!`/`commit!`/`rollback!`
#   - Comment- and quote-aware SQL placeholder counter (`--`, `/* */`, `'...'`, `"..."`)

module StdDataSqlite

import std.prelude
import std.error
import std.os.ffi

# ============================================================
# Formally Verified SQLite Bind & Column Index Kernels
# ============================================================

pub verified total def sqlite_bind_index(zero_based: Int64) -> res: Int64
  requires zero_based >= 0 && zero_based < 999999
  ensures  res == zero_based + 1 && res >= 1

  zero_based + 1
end

pub verified total def sqlite_col_in_bounds?(col: Int64, ncols: Int64) -> res: Bool
  requires ncols >= 0
  ensures  res == (col >= 0 && col < ncols)

  col >= 0 && col < ncols
end

# ============================================================
# 1. Safe SQL Identifier & Comment/Quote-Aware Placeholder Analysis
# ============================================================

pub def ident_safe?(ident: StrView) -> Bool
  len = ident.size
  return false if len == 0 || len > 128
  b0 = ident.byte_at(0)
  ok0 = (b0 >= 65_u8 && b0 <= 90_u8) || (b0 >= 97_u8 && b0 <= 122_u8) || b0 == 95_u8
  return false if !ok0
  i = 1
  while i < len
    b = ident.byte_at(i)
    ok = (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8) || b == 95_u8
    return false if !ok
    i += 1
  end
  true
end

# Counts `?`, `?N`, and `$N` placeholders while skipping:
#   - `-- ... \n` line comments
#   - `/* ... */` block comments
#   - `'...'` single-quoted string literals (with `''` escape)
#   - `"..."` double-quoted identifiers (with `""` escape)
pub def placeholder_count(sql: StrView) -> Int64
  len = sql.size
  next_idx = 1
  max_param = 0
  i = 0

  while i < len
    b = sql.byte_at(i)
    if b == 45_u8 && i + 1 < len && sql.byte_at(i + 1) == 45_u8
      # Line comment `-- ...` until newline
      i += 2
      while i < len && sql.byte_at(i) != 10_u8
        i += 1
      end
      if i < len
        i += 1
      end
    elsif b == 47_u8 && i + 1 < len && sql.byte_at(i + 1) == 42_u8
      # Block comment `/* ... */`
      i += 2
      while i + 1 < len
        if sql.byte_at(i) == 42_u8 && sql.byte_at(i + 1) == 47_u8
          i += 2
          break
        end
        i += 1
      end
      if i == len - 1
        i = len
      end
    elsif b == 39_u8
      # Single-quoted SQL string literal `'...'`
      i += 1
      while i < len
        if sql.byte_at(i) == 39_u8
          if i + 1 < len && sql.byte_at(i + 1) == 39_u8
            i += 2
            next
          end
          i += 1
          break
        end
        i += 1
      end
    elsif b == 34_u8
      # Double-quoted SQL identifier `"..."`
      i += 1
      while i < len
        if sql.byte_at(i) == 34_u8
          if i + 1 < len && sql.byte_at(i + 1) == 34_u8
            i += 2
            next
          end
          i += 1
          break
        end
        i += 1
      end
    elsif b == 63_u8
      # `?` or `?N` (SQLite numbers anonymous `?` at `max_param + 1`)
      if i + 1 < len && sql.byte_at(i + 1) >= 49_u8 && sql.byte_at(i + 1) <= 57_u8
        j = i + 1
        num = 0
        while j < len && sql.byte_at(j) >= 48_u8 && sql.byte_at(j) <= 57_u8
          num = num * 10 + (sql.byte_at(j) - 48_u8).to_i64
          j += 1
        end
        if num > max_param
          max_param = num
        end
        if num >= next_idx
          next_idx = num + 1
        end
        i = j
      else
        if next_idx > max_param
          max_param = next_idx
        end
        next_idx += 1
        i += 1
      end
    elsif b == 36_u8 && i + 1 < len && sql.byte_at(i + 1) >= 49_u8 && sql.byte_at(i + 1) <= 57_u8
      j = i + 1
      num = 0
      while j < len && sql.byte_at(j) >= 48_u8 && sql.byte_at(j) <= 57_u8
        num = num * 10 + (sql.byte_at(j) - 48_u8).to_i64
        j += 1
      end
      if num > max_param
        max_param = num
      end
      if num >= next_idx
        next_idx = num + 1
      end
      i = j
    else
      i += 1
    end
  end

  max_param
end

# ============================================================
# 2. Typed SqlValue & Parameterized SqlQuery
# ============================================================

pub enum SqlValue = Null | Int(Int64) | Real(Float64) | Text(String) | Blob(Array[UInt8])

pub struct SqlQuery
  sql: String
  params: Array[SqlValue]
end

impl SqlQuery
  pub def of(sql: StrView) -> SqlQuery
    SqlQuery.new(sql: sql.to_string, params: Array[SqlValue].new)
  end

  pub def bind_null!
    @params.push!(SqlValue::Null)
  end

  pub def bind_int!(val: Int64)
    @params.push!(SqlValue::Int(val))
  end

  pub def bind_real!(val: Float64)
    @params.push!(SqlValue::Real(val))
  end

  pub def bind_text!(val: StrView)
    @params.push!(SqlValue::Text(val.to_string))
  end

  pub def bind_blob!(data: Bytes)
    @params.push!(SqlValue::Blob(data.to_array))
  end

  pub def bind_blob_array!(data: Array[UInt8])
    @params.push!(SqlValue::Blob(data.as_bytes.to_array))
  end

  pub def bind_value!(val: SqlValue)
    @params.push!(val)
  end

  pub def param_count -> Int64
    @params.size.to_int
  end

  pub def sql_text -> StrView
    @sql.as_str
  end
end

pub def validate_query(q: SqlQuery) -> Result[Unit, DbError]
  expected = placeholder_count(q.sql)
  actual = q.params.size.to_int
  if expected != actual
    Err(DbError.of(25, "SQL parameter count mismatch: query expects #{expected}, bound #{actual}"))
  else
    Ok(Unit)
  end
end

# ============================================================
# 3. Audited SQLite3 C FFI Bindings (`extern_spec("sqlite3")`)
# ============================================================

# SQLite3 open_v2 flags
pub const SQLITE_OPEN_READONLY: Int32 = 1_i32
pub const SQLITE_OPEN_READWRITE: Int32 = 2_i32
pub const SQLITE_OPEN_CREATE: Int32 = 4_i32
pub const SQLITE_OPEN_URI: Int32 = 64_i32
pub const SQLITE_OPEN_MEMORY: Int32 = 128_i32
pub const SQLITE_OPEN_NOMUTEX: Int32 = 32768_i32
pub const SQLITE_OPEN_FULLMUTEX: Int32 = 65536_i32

extern_spec("dm_rt")
  def sq_rt_read_u64(base: RawPtr, offset: UInt64) -> UInt64 as "dm_rt_ffi_read_u64"
  def sq_rt_atomic_load(p: RawPtr, order: Int32) -> Int64 as "dm_atomic_i64_load"
  def sq_rt_atomic_store(p: RawPtr, val: Int64, order: Int32) as "dm_atomic_i64_store"
  def sq_rt_atomic_fetch_add(p: RawPtr, delta: Int64, order: Int32) -> Int64 as "dm_atomic_i64_fetch_add"
  def sq_rt_atomic_fetch_sub(p: RawPtr, delta: Int64, order: Int32) -> Int64 as "dm_atomic_i64_fetch_sub"
  def sq_rt_write_u64(base: RawPtr, offset: UInt64, val: UInt64) as "dm_rt_ffi_write_u64"
end

#[cfg(unix)]
extern_spec("sqlite3", link: "sqlite3", allocator: :custom(free: "sqlite3_free"))
  def c_libversion -> borrows_static ffi.CStr as "sqlite3_libversion"
  def c_open(borrows filename: ffi.CStr, mut out_db: RawPtr) -> Int32 as "sqlite3_open"
  def c_open_v2(borrows filename: ffi.CStr, mut out_db: RawPtr, flags: Int32, z_vfs: RawPtr) -> Int32 as "sqlite3_open_v2"
  def c_close(db: RawPtr) -> Int32 as "sqlite3_close"
  def c_close_v2(db: RawPtr) -> Int32 as "sqlite3_close_v2"
  def c_exec(db: RawPtr, borrows sql: ffi.CStr, cb: RawPtr, arg: RawPtr, mut errmsg: RawPtr) -> Int32 as "sqlite3_exec"
  def c_free(ptr: RawPtr) as "sqlite3_free"
  def c_errmsg(db: RawPtr) -> borrows_from(db) ffi.CStr as "sqlite3_errmsg"
  def c_changes(db: RawPtr) -> res: Int32 as "sqlite3_changes"
    ensures res >= 0_i32
  end
  def c_last_insert_rowid(db: RawPtr) -> Int64 as "sqlite3_last_insert_rowid"
  def c_busy_timeout(db: RawPtr, ms: Int32) -> Int32 as "sqlite3_busy_timeout"
  def c_prepare_v2(db: RawPtr, borrows sql: ffi.CStr, n_byte: Int32, mut out_stmt: RawPtr, tail: RawPtr) -> Int32 as "sqlite3_prepare_v2"
  def c_step(stmt: RawPtr) -> Int32 as "sqlite3_step"
  def c_reset(stmt: RawPtr) -> Int32 as "sqlite3_reset"
  def c_clear_bindings(stmt: RawPtr) -> Int32 as "sqlite3_clear_bindings"
  def c_finalize(stmt: RawPtr) -> Int32 as "sqlite3_finalize"
  def c_bind_parameter_index(stmt: RawPtr, borrows name: ffi.CStr) -> Int32 as "sqlite3_bind_parameter_index"
  def c_bind_null(stmt: RawPtr, idx: UInt32) -> Int32 as "sqlite3_bind_null"
  def c_bind_int64(stmt: RawPtr, idx: UInt32, val: Int64) -> Int32 as "sqlite3_bind_int64"
  def c_bind_double(stmt: RawPtr, idx: UInt32, val: Float64) -> Int32 as "sqlite3_bind_double"
  def c_bind_text(stmt: RawPtr, idx: UInt32, borrows text: ffi.CStr, n_bytes: Int32, destructor: Int64) -> Int32 as "sqlite3_bind_text"
  def c_bind_blob(stmt: RawPtr, idx: UInt32, borrows data: RawPtr, n_bytes: Int32, destructor: Int64) -> Int32 as "sqlite3_bind_blob"
  def c_column_count(stmt: RawPtr) -> res: Int32 as "sqlite3_column_count"
    ensures res >= 0_i32
  end
  def c_column_type(stmt: RawPtr, col: UInt32) -> Int32 as "sqlite3_column_type"
  def c_column_name(stmt: RawPtr, col: UInt32) -> borrows_from(stmt) ffi.CStr as "sqlite3_column_name"
  def c_column_text(stmt: RawPtr, col: UInt32) -> borrows_from(stmt) ffi.CStr as "sqlite3_column_text"
  def c_column_text_raw(stmt: RawPtr, col: UInt32) -> borrows_from(stmt) RawPtr as "sqlite3_column_text"
  def c_column_int64(stmt: RawPtr, col: UInt32) -> Int64 as "sqlite3_column_int64"
  def c_column_double(stmt: RawPtr, col: UInt32) -> Float64 as "sqlite3_column_double"
  def c_column_blob(stmt: RawPtr, col: UInt32) -> borrows_from(stmt) RawPtr as "sqlite3_column_blob"
  def c_column_bytes(stmt: RawPtr, col: UInt32) -> res: Int32 as "sqlite3_column_bytes"
    ensures res >= 0_i32
  end
end

#[cfg(windows)]
extern_spec("sqlite3", link: "sqlite3", allocator: :custom(free: "sqlite3_free"))
  def c_libversion -> borrows_static ffi.CStr as "sqlite3_libversion"
  def c_open(borrows filename: ffi.CStr, mut out_db: RawPtr) -> Int32 as "sqlite3_open"
  def c_open_v2(borrows filename: ffi.CStr, mut out_db: RawPtr, flags: Int32, z_vfs: RawPtr) -> Int32 as "sqlite3_open_v2"
  def c_close(db: RawPtr) -> Int32 as "sqlite3_close"
  def c_close_v2(db: RawPtr) -> Int32 as "sqlite3_close_v2"
  def c_exec(db: RawPtr, borrows sql: ffi.CStr, cb: RawPtr, arg: RawPtr, mut errmsg: RawPtr) -> Int32 as "sqlite3_exec"
  def c_free(ptr: RawPtr) as "sqlite3_free"
  def c_errmsg(db: RawPtr) -> borrows_from(db) ffi.CStr as "sqlite3_errmsg"
  def c_changes(db: RawPtr) -> res: Int32 as "sqlite3_changes"
    ensures res >= 0_i32
  end
  def c_last_insert_rowid(db: RawPtr) -> Int64 as "sqlite3_last_insert_rowid"
  def c_busy_timeout(db: RawPtr, ms: Int32) -> Int32 as "sqlite3_busy_timeout"
  def c_prepare_v2(db: RawPtr, borrows sql: ffi.CStr, n_byte: Int32, mut out_stmt: RawPtr, tail: RawPtr) -> Int32 as "sqlite3_prepare_v2"
  def c_step(stmt: RawPtr) -> Int32 as "sqlite3_step"
  def c_reset(stmt: RawPtr) -> Int32 as "sqlite3_reset"
  def c_clear_bindings(stmt: RawPtr) -> Int32 as "sqlite3_clear_bindings"
  def c_finalize(stmt: RawPtr) -> Int32 as "sqlite3_finalize"
  def c_bind_parameter_index(stmt: RawPtr, borrows name: ffi.CStr) -> Int32 as "sqlite3_bind_parameter_index"
  def c_bind_null(stmt: RawPtr, idx: UInt32) -> Int32 as "sqlite3_bind_null"
  def c_bind_int64(stmt: RawPtr, idx: UInt32, val: Int64) -> Int32 as "sqlite3_bind_int64"
  def c_bind_double(stmt: RawPtr, idx: UInt32, val: Float64) -> Int32 as "sqlite3_bind_double"
  def c_bind_text(stmt: RawPtr, idx: UInt32, borrows text: ffi.CStr, n_bytes: Int32, destructor: Int64) -> Int32 as "sqlite3_bind_text"
  def c_bind_blob(stmt: RawPtr, idx: UInt32, borrows data: RawPtr, n_bytes: Int32, destructor: Int64) -> Int32 as "sqlite3_bind_blob"
  def c_column_count(stmt: RawPtr) -> res: Int32 as "sqlite3_column_count"
    ensures res >= 0_i32
  end
  def c_column_type(stmt: RawPtr, col: UInt32) -> Int32 as "sqlite3_column_type"
  def c_column_name(stmt: RawPtr, col: UInt32) -> borrows_from(stmt) ffi.CStr as "sqlite3_column_name"
  def c_column_text(stmt: RawPtr, col: UInt32) -> borrows_from(stmt) ffi.CStr as "sqlite3_column_text"
  def c_column_text_raw(stmt: RawPtr, col: UInt32) -> borrows_from(stmt) RawPtr as "sqlite3_column_text"
  def c_column_int64(stmt: RawPtr, col: UInt32) -> Int64 as "sqlite3_column_int64"
  def c_column_double(stmt: RawPtr, col: UInt32) -> Float64 as "sqlite3_column_double"
  def c_column_blob(stmt: RawPtr, col: UInt32) -> borrows_from(stmt) RawPtr as "sqlite3_column_blob"
  def c_column_bytes(stmt: RawPtr, col: UInt32) -> res: Int32 as "sqlite3_column_bytes"
    ensures res >= 0_i32
  end
end

# Shared atomic refcounted control block [alive: AtomicI64, ref_count: AtomicI64, db_raw: UInt64]
# preventing UAF/TOCTOU races when `SqliteDb.close!` runs while `PreparedStmt` or `Transaction`
# handles still exist: `sqlite3_close_v2` is deferred until the last control-block reference drops.
def ctrl_alloc(db_raw: RawPtr) -> RawPtr
  p = Ffi.alloc(24_u64)
  if !Ffi.null?(p)
    trusted(reason: "ctrl block allocated for 24 bytes (8-byte aligned): offset 0 = alive(1), offset 8 = ref_count(1), offset 16 = db_raw") do
      dm_rt.sq_rt_atomic_store(p, 1, 3_i32)
      dm_rt.sq_rt_atomic_store(ffi.ptr_add(p, 8_u64), 1, 3_i32)
      dm_rt.sq_rt_write_u64(p, 16_u64, ffi.ptr_to_u64(db_raw))
    end
  end
  p
end

def ctrl_alive?(ctrl: RawPtr) -> Bool
  return false if Ffi.null?(ctrl)
  v = trusted(reason: "atomic Acquire load of alive flag at offset 0 of valid 16-byte ctrl block") do
    dm_rt.sq_rt_atomic_load(ctrl, 2_i32)
  end
  v != 0
end

def ctrl_mark_closed!(ctrl: RawPtr)
  return if Ffi.null?(ctrl)
  trusted(reason: "atomic Release store clearing alive flag at offset 0 of valid 16-byte ctrl block") do
    dm_rt.sq_rt_atomic_store(ctrl, 0, 3_i32)
  end
end

def ctrl_retain!(ctrl: RawPtr)
  return if Ffi.null?(ctrl)
  trusted(reason: "atomic fetch_add incrementing ref_count at offset 8 of valid 16-byte ctrl block") do
    _ = dm_rt.sq_rt_atomic_fetch_add(ffi.ptr_add(ctrl, 8_u64), 1, 4_i32)
  end
end

def ctrl_release!(ctrl: RawPtr)
  return if Ffi.null?(ctrl)
  should_free = trusted(reason: "atomic AcqRel fetch_sub decrementing ref_count at offset 8 of valid 24-byte ctrl block") do
    prev = dm_rt.sq_rt_atomic_fetch_sub(ffi.ptr_add(ctrl, 8_u64), 1, 4_i32)
    prev <= 1
  end
  if should_free
    trusted(reason: "last reference dropped: close owned sqlite3* via sqlite3_close_v2 and free ctrl block") do
      raw_addr = dm_rt.sq_rt_read_u64(ctrl, 16_u64)
      db_ptr = ffi.u64_to_ptr(raw_addr)
      if !Ffi.null?(db_ptr)
        _ = sqlite3.c_close_v2(db_ptr)
      end
      Ffi.free(ctrl)
    end
  end
end

pub def libversion -> String
  trusted(reason: "sqlite3_libversion returns a static NUL-terminated library version string") do
    Ffi.from_cstr(sqlite3.c_libversion)
  end
end

def db_errmsg(db_raw: RawPtr) -> String
  return "database is closed" if Ffi.null?(db_raw)
  trusted(reason: "db_raw is non-null; sqlite3_errmsg returns a valid NUL-terminated C string") do
    Ffi.from_cstr(sqlite3.c_errmsg(db_raw))
  end
end

# ============================================================
# 4. Typed Result Row (`SqliteRow`)
# ============================================================

pub struct SqliteRow
  cols: Array[String]
  values: Array[SqlValue]
end

def clone_sql_value(v: SqlValue) -> SqlValue
  match v
    when SqlValue::Null then SqlValue::Null
    when SqlValue::Int(x) then SqlValue::Int(x)
    when SqlValue::Real(x) then SqlValue::Real(x)
    when SqlValue::Text(s) then SqlValue::Text(s.clone)
    when SqlValue::Blob(b) then SqlValue::Blob(b.as_bytes.to_array)
  end
end

impl SqliteRow
  pub def col_count -> Int64
    @cols.size.to_int
  end

  pub def col_name(idx: Int64) -> Option[StrView]
    if idx < 0 || idx >= @cols.size.to_int
      None
    else
      Some(@cols[idx].as_str)
    end
  end

  pub def get(idx: Int64) -> Option[SqlValue]
    if idx < 0 || idx >= @values.size.to_int
      None
    else
      Some(clone_sql_value(@values[idx]))
    end
  end

  pub def get_by_name(name: StrView) -> Option[SqlValue]
    n = @cols.size.to_int
    i = 0
    while i < n
      if @cols[i] == name
        return Some(clone_sql_value(@values[i]))
      end
      i += 1
    end
    None
  end

  pub def is_null?(idx: Int64) -> Bool
    return true if idx < 0 || idx >= @values.size.to_int
    match @values[idx]
      when SqlValue::Null then true
      when _ then false
    end
  end

  pub def null?(idx: Int64) -> Bool
    is_null?(idx)
  end

  pub def get_text(idx: Int64) -> Option[String]
    return None if idx < 0 || idx >= @values.size.to_int
    match @values[idx]
      when SqlValue::Text(s) then Some(s.clone)
      when _ then None
    end
  end

  pub def get_int(idx: Int64) -> Option[Int64]
    return None if idx < 0 || idx >= @values.size.to_int
    match @values[idx]
      when SqlValue::Int(v) then Some(v)
      when _ then None
    end
  end

  pub def get_real(idx: Int64) -> Option[Float64]
    return None if idx < 0 || idx >= @values.size.to_int
    match @values[idx]
      when SqlValue::Real(v) then Some(v)
      when _ then None
    end
  end

  pub def get_blob(idx: Int64) -> Option[Array[UInt8]]
    return None if idx < 0 || idx >= @values.size.to_int
    match @values[idx]
      when SqlValue::Blob(b) then Some(b.as_bytes.to_array)
      when _ then None
    end
  end
end

# ============================================================
# 5. Internal Row Extraction & Binding Helpers
# ============================================================

def read_current_row(stmt: RawPtr) -> SqliteRow
  col_cnt = trusted(reason: "stmt is a valid stepped sqlite3_stmt* returning SQLITE_ROW") do
    sqlite3.c_column_count(stmt).to_i64
  end
  cnames = Array[String].with_capacity(col_cnt.to_u64)
  cvals = Array[SqlValue].with_capacity(col_cnt.to_u64)
  c = 0
  while c < col_cnt
    cu = c.to_u32
    cname = trusted(reason: "cu < col_cnt; sqlite3_column_name returns valid UTF-8 C string") do
      Ffi.from_cstr(sqlite3.c_column_name(stmt, cu))
    end
    ctype = trusted(reason: "cu < col_cnt; sqlite3_column_type inspects storage class") do
      sqlite3.c_column_type(stmt, cu).to_i64
    end
    cval = if ctype == 1
      iv = trusted(reason: "SQLITE_INTEGER column extracted via sqlite3_column_int64") do
        sqlite3.c_column_int64(stmt, cu)
      end
      SqlValue::Int(iv)
    elsif ctype == 2
      fv = trusted(reason: "SQLITE_FLOAT column extracted via sqlite3_column_double") do
        sqlite3.c_column_double(stmt, cu)
      end
      SqlValue::Real(fv)
    elsif ctype == 3
      txt = trusted(reason: "SQLite requires calling sqlite3_column_text before sqlite3_column_bytes; copying exact nbytes preserves embedded NULs") do
        ptr = sqlite3.c_column_text_raw(stmt, cu)
        nbytes = sqlite3.c_column_bytes(stmt, cu).to_i64
        if nbytes <= 0 || Ffi.null?(ptr)
          String.new
        else
          Ffi.string_from_ptr(ptr, nbytes.to_size)
        end
      end
      SqlValue::Text(txt)
    elsif ctype == 4
      blob_arr = trusted(reason: "SQLite requires calling sqlite3_column_blob before sqlite3_column_bytes") do
        ptr = sqlite3.c_column_blob(stmt, cu)
        nbytes = sqlite3.c_column_bytes(stmt, cu).to_i64
        if nbytes <= 0 || Ffi.null?(ptr)
          Array[UInt8].new
        else
          Ffi.bytes_from_ptr(ptr, nbytes).to_array
        end
      end
      SqlValue::Blob(blob_arr)
    else
      SqlValue::Null
    end
    cnames.push!(cname)
    cvals.push!(cval)
    c += 1
  end
  SqliteRow.new(cols: take cnames, values: take cvals)
end

def bind_raw_blob(stmt: RawPtr, p_idx: UInt32, data: Bytes) -> Int64
  n = data.size.to_i64
  return 18 if n < 0 || n > 2147483647
  # SQLite treats NULL ptr in sqlite3_bind_blob as SQL NULL even when n==0;
  # use a non-null sentinel slice address with length 0 to preserve empty BLOB X''.
  sentinel = " "
  ptr = if n == 0 then sentinel.as_bytes.as_ptr else data.as_ptr end
  n32: Int32 = n
  trusted(reason: "SQLITE_TRANSIENT (-1) copies n32 valid bytes from ptr immediately") do
    sqlite3.c_bind_blob(stmt, p_idx, ptr, n32, -1).to_i64
  end
end

def bind_raw_text(stmt: RawPtr, p_idx: UInt32, s: StrView) -> Int64
  n = s.size
  return 18 if n > 2147483647
  n32: Int32 = n
  s_owned = s.to_string
  trusted(reason: "SQLITE_TRANSIENT (-1) copies exact n32 bytes from s_owned.as_cstr immediately, preserving embedded NULs") do
    sqlite3.c_bind_text(stmt, p_idx, s_owned.as_cstr, n32, -1).to_i64
  end
end

def bind_value_at(stmt: RawPtr, p_idx: UInt32, val: SqlValue) -> Int64
  match val
    when SqlValue::Null
      trusted(reason: "stmt is a valid sqlite3_stmt* and p_idx is 1-based") do
        sqlite3.c_bind_null(stmt, p_idx).to_i64
      end
    when SqlValue::Int(v)
      trusted(reason: "stmt is a valid sqlite3_stmt* and p_idx is 1-based") do
        sqlite3.c_bind_int64(stmt, p_idx, v).to_i64
      end
    when SqlValue::Real(v)
      trusted(reason: "stmt is a valid sqlite3_stmt* and p_idx is 1-based") do
        sqlite3.c_bind_double(stmt, p_idx, v).to_i64
      end
    when SqlValue::Text(s)
      bind_raw_text(stmt, p_idx, s)
    when SqlValue::Blob(b)
      bind_raw_blob(stmt, p_idx, b.as_bytes)
  end
end

def exec_raw_sql(db_raw: RawPtr, sql: StrView) -> Result[Unit, DbError]
  err_ptr = Ffi.null
  sql_owned = sql.to_string
  rc = trusted(reason: "sqlite3_exec executes NUL-terminated SQL batch with NULL callback and captures errmsg") do
    sqlite3.c_exec(db_raw, sql_owned.as_cstr, Ffi.null, Ffi.null, mut err_ptr).to_i64
  end
  if rc != 0
    msg = if !Ffi.null?(err_ptr)
      m = trusted(reason: "extracting sqlite3_exec error message and freeing via sqlite3_free") do
        s = Ffi.from_cstr(err_ptr)
        sqlite3.c_free(err_ptr)
        s
      end
      m
    else
      db_errmsg(db_raw)
    end
    return Err(DbError.of(rc, msg))
  end
  if !Ffi.null?(err_ptr)
    trusted(reason: "freeing sqlite3_exec errmsg pointer") do
      sqlite3.c_free(err_ptr)
    end
  end
  Ok(Unit)
end

# ============================================================
# 6. RAII Reusable PreparedStmt (`impl Drop` -> `sqlite3_finalize`)
# ============================================================

pub struct PreparedStmt
  db_raw: RawPtr
  stmt: RawPtr
  ctrl: RawPtr
end

impl Drop for PreparedStmt
  def drop!
    close!
  end
end

impl PreparedStmt
  pub def open? -> Bool
    !Ffi.null?(@stmt) && ctrl_alive?(@ctrl)
  end

  pub def close!
    if !Ffi.null?(@stmt)
      trusted(reason: "sqlite3_finalize releases the owned sqlite3_stmt* handle exactly once") do
        sqlite3.c_finalize(@stmt)
      end
      @stmt = Ffi.null
    end
    if !Ffi.null?(@ctrl)
      ctrl_release!(@ctrl)
      @ctrl = Ffi.null
    end
    @db_raw = Ffi.null
  end

  pub def param_index(name: StrView) -> Option[Int64]
    return None if Ffi.null?(@stmt) || !ctrl_alive?(@ctrl) || name.empty?
    name_owned = name.to_string
    idx = trusted(reason: "sqlite3_bind_parameter_index looks up 1-based parameter index for NUL-terminated name") do
      sqlite3.c_bind_parameter_index(@stmt, name_owned.as_cstr).to_i64
    end
    if idx >= 1 then Some(idx) else None end
  end

  pub def bind_null!(idx: Int64) -> Result[Unit, DbError]
    return Err(DbError.of(21, "statement is finalized")) if Ffi.null?(@stmt)
    return Err(DbError.of(21, "database is closed")) if !ctrl_alive?(@ctrl)
    return Err(DbError.of(25, "bind index out of range (must be 1..=2147483647)")) if idx < 1 || idx > 2147483647
    rc = trusted(reason: "@stmt is non-null and idx is 1-based") do
      sqlite3.c_bind_null(@stmt, idx.to_u32).to_i64
    end
    if rc != 0
      Err(DbError.of(rc, db_errmsg(@db_raw)))
    else
      Ok(Unit)
    end
  end

  pub def bind_int!(idx: Int64, val: Int64) -> Result[Unit, DbError]
    return Err(DbError.of(21, "statement is finalized")) if Ffi.null?(@stmt)
    return Err(DbError.of(21, "database is closed")) if !ctrl_alive?(@ctrl)
    return Err(DbError.of(25, "bind index out of range (must be 1..=2147483647)")) if idx < 1 || idx > 2147483647
    rc = trusted(reason: "@stmt is non-null and idx is 1-based") do
      sqlite3.c_bind_int64(@stmt, idx.to_u32, val).to_i64
    end
    if rc != 0
      Err(DbError.of(rc, db_errmsg(@db_raw)))
    else
      Ok(Unit)
    end
  end

  pub def bind_real!(idx: Int64, val: Float64) -> Result[Unit, DbError]
    return Err(DbError.of(21, "statement is finalized")) if Ffi.null?(@stmt)
    return Err(DbError.of(21, "database is closed")) if !ctrl_alive?(@ctrl)
    return Err(DbError.of(25, "bind index out of range (must be 1..=2147483647)")) if idx < 1 || idx > 2147483647
    rc = trusted(reason: "@stmt is non-null and idx is 1-based") do
      sqlite3.c_bind_double(@stmt, idx.to_u32, val).to_i64
    end
    if rc != 0
      Err(DbError.of(rc, db_errmsg(@db_raw)))
    else
      Ok(Unit)
    end
  end

  pub def bind_text!(idx: Int64, val: StrView) -> Result[Unit, DbError]
    return Err(DbError.of(21, "statement is finalized")) if Ffi.null?(@stmt)
    return Err(DbError.of(21, "database is closed")) if !ctrl_alive?(@ctrl)
    return Err(DbError.of(25, "bind index out of range (must be 1..=2147483647)")) if idx < 1 || idx > 2147483647
    rc = bind_raw_text(@stmt, idx.to_u32, val)
    if rc != 0
      Err(DbError.of(rc, db_errmsg(@db_raw)))
    else
      Ok(Unit)
    end
  end

  pub def bind_blob!(idx: Int64, data: Bytes) -> Result[Unit, DbError]
    return Err(DbError.of(21, "statement is finalized")) if Ffi.null?(@stmt)
    return Err(DbError.of(21, "database is closed")) if !ctrl_alive?(@ctrl)
    return Err(DbError.of(25, "bind index out of range (must be 1..=2147483647)")) if idx < 1 || idx > 2147483647
    rc = bind_raw_blob(@stmt, idx.to_u32, data)
    if rc != 0
      Err(DbError.of(rc, db_errmsg(@db_raw)))
    else
      Ok(Unit)
    end
  end

  pub def bind_value!(idx: Int64, val: SqlValue) -> Result[Unit, DbError]
    return Err(DbError.of(21, "statement is finalized")) if Ffi.null?(@stmt)
    return Err(DbError.of(21, "database is closed")) if !ctrl_alive?(@ctrl)
    return Err(DbError.of(25, "bind index out of range (must be 1..=2147483647)")) if idx < 1 || idx > 2147483647
    rc = bind_value_at(@stmt, idx.to_u32, val)
    if rc != 0
      Err(DbError.of(rc, db_errmsg(@db_raw)))
    else
      Ok(Unit)
    end
  end

  pub def bind_named_null!(name: StrView) -> Result[Unit, DbError]
    idx = param_index(name)
    if idx.none?
      return Err(DbError.of(25, "unknown SQL named parameter: #{name}"))
    end
    bind_null!(idx.unwrap)
  end

  pub def bind_named_int!(name: StrView, val: Int64) -> Result[Unit, DbError]
    idx = param_index(name)
    if idx.none?
      return Err(DbError.of(25, "unknown SQL named parameter: #{name}"))
    end
    bind_int!(idx.unwrap, val)
  end

  pub def bind_named_real!(name: StrView, val: Float64) -> Result[Unit, DbError]
    idx = param_index(name)
    if idx.none?
      return Err(DbError.of(25, "unknown SQL named parameter: #{name}"))
    end
    bind_real!(idx.unwrap, val)
  end

  pub def bind_named_text!(name: StrView, val: StrView) -> Result[Unit, DbError]
    idx = param_index(name)
    if idx.none?
      return Err(DbError.of(25, "unknown SQL named parameter: #{name}"))
    end
    bind_text!(idx.unwrap, val)
  end

  pub def bind_named_blob!(name: StrView, data: Bytes) -> Result[Unit, DbError]
    idx = param_index(name)
    if idx.none?
      return Err(DbError.of(25, "unknown SQL named parameter: #{name}"))
    end
    bind_blob!(idx.unwrap, data)
  end

  pub def bind_named_value!(name: StrView, val: SqlValue) -> Result[Unit, DbError]
    idx = param_index(name)
    if idx.none?
      return Err(DbError.of(25, "unknown SQL named parameter: #{name}"))
    end
    bind_value!(idx.unwrap, val)
  end

  pub def step_row! -> Result[Option[SqliteRow], DbError]
    return Err(DbError.of(21, "statement is finalized")) if Ffi.null?(@stmt)
    return Err(DbError.of(21, "database is closed")) if !ctrl_alive?(@ctrl)
    rc = trusted(reason: "@stmt is a valid prepared sqlite3_stmt*") do
      sqlite3.c_step(@stmt).to_i64
    end
    if rc == 100
      Ok(Some(read_current_row(@stmt)))
    elsif rc == 101
      Ok(None)
    else
      Err(DbError.of(rc, db_errmsg(@db_raw)))
    end
  end

  pub def exec_step! -> Result[Int64, DbError]
    return Err(DbError.of(21, "statement is finalized")) if Ffi.null?(@stmt)
    return Err(DbError.of(21, "database is closed")) if !ctrl_alive?(@ctrl)
    rc = trusted(reason: "@stmt is a valid prepared sqlite3_stmt*") do
      sqlite3.c_step(@stmt).to_i64
    end
    if rc != 101 && rc != 100
      return Err(DbError.of(rc, db_errmsg(@db_raw)))
    end
    ch = if Ffi.null?(@db_raw)
      0
    else
      trusted(reason: "@db_raw is non-null; query affected row count") do
        sqlite3.c_changes(@db_raw).to_i64
      end
    end
    Ok(ch)
  end

  pub def reset! -> Result[Unit, DbError]
    return Err(DbError.of(21, "statement is finalized")) if Ffi.null?(@stmt)
    return Err(DbError.of(21, "database is closed")) if !ctrl_alive?(@ctrl)
    rc = trusted(reason: "sqlite3_reset resets prepared statement for re-execution") do
      sqlite3.c_reset(@stmt).to_i64
    end
    if rc != 0
      Err(DbError.of(rc, db_errmsg(@db_raw)))
    else
      Ok(Unit)
    end
  end

  pub def clear_bindings! -> Result[Unit, DbError]
    return Err(DbError.of(21, "statement is finalized")) if Ffi.null?(@stmt)
    return Err(DbError.of(21, "database is closed")) if !ctrl_alive?(@ctrl)
    rc = trusted(reason: "sqlite3_clear_bindings resets all bound parameters to NULL") do
      sqlite3.c_clear_bindings(@stmt).to_i64
    end
    if rc != 0
      Err(DbError.of(rc, db_errmsg(@db_raw)))
    else
      Ok(Unit)
    end
  end
end

# ============================================================
# 7. RAII Transaction Guard (Auto-Rollback on Drop)
# ============================================================

pub struct Transaction
  db_raw: RawPtr
  ctrl: RawPtr
  active: Bool
end

impl Drop for Transaction
  def drop!
    if @active && !Ffi.null?(@db_raw) && ctrl_alive?(@ctrl)
      _ = exec_raw_sql(@db_raw, "ROLLBACK")
      @active = false
    end
    if !Ffi.null?(@ctrl)
      ctrl_release!(@ctrl)
      @ctrl = Ffi.null
    end
    @db_raw = Ffi.null
  end
end

impl Transaction
  pub def active? -> Bool
    @active && !Ffi.null?(@db_raw) && ctrl_alive?(@ctrl)
  end

  pub def exec!(sql: StrView) -> Result[Unit, DbError]
    return Err(DbError.of(21, "transaction is no longer active")) if !@active
    return Err(DbError.of(21, "database is closed")) if Ffi.null?(@db_raw) || !ctrl_alive?(@ctrl)
    exec_raw_sql(@db_raw, sql)
  end

  pub def prepare(sql: StrView) -> Result[PreparedStmt, DbError]
    return Err(DbError.of(21, "transaction is no longer active")) if !@active
    return Err(DbError.of(21, "database is closed")) if Ffi.null?(@db_raw) || !ctrl_alive?(@ctrl)
    stmt = Ffi.null
    sql_owned = sql.to_string
    rc = trusted(reason: "@db_raw is non-null and live; prepare SQL statement into owned sqlite3_stmt*") do
      sqlite3.c_prepare_v2(@db_raw, sql_owned.as_cstr, -1_i32, mut stmt, Ffi.null).to_i64
    end
    if rc != 0
      return Err(DbError.of(rc, db_errmsg(@db_raw)))
    end
    if Ffi.null?(stmt)
      return Err(DbError.of(21, "empty or comment-only SQL statement"))
    end
    ctrl_retain!(@ctrl)
    Ok(PreparedStmt.new(db_raw: @db_raw, stmt: stmt, ctrl: @ctrl))
  end

  pub def commit! -> Result[Unit, DbError]
    return Err(DbError.of(21, "transaction is no longer active")) if !@active
    return Err(DbError.of(21, "database is closed")) if Ffi.null?(@db_raw) || !ctrl_alive?(@ctrl)
    res = exec_raw_sql(@db_raw, "COMMIT")
    if res.ok?
      @active = false
      if !Ffi.null?(@ctrl)
        ctrl_release!(@ctrl)
        @ctrl = Ffi.null
      end
      @db_raw = Ffi.null
    end
    res
  end

  pub def rollback! -> Result[Unit, DbError]
    return Ok(Unit) if !@active
    @active = false
    res = if Ffi.null?(@db_raw) || !ctrl_alive?(@ctrl)
      Err(DbError.of(21, "database is closed"))
    else
      exec_raw_sql(@db_raw, "ROLLBACK")
    end
    if !Ffi.null?(@ctrl)
      ctrl_release!(@ctrl)
      @ctrl = Ffi.null
    end
    @db_raw = Ffi.null
    res
  end
end

# ============================================================
# 8. RAII SqliteDb Handle (`impl Drop` -> `sqlite3_close_v2`)
# ============================================================

pub struct SqliteDb
  raw: RawPtr
  ctrl: RawPtr
end

impl Drop for SqliteDb
  def drop!
    close!
  end
end

impl SqliteDb
  pub def open_with_flags(path: StrView, flags: Int32) -> Result[SqliteDb, DbError]
    db_ptr = Ffi.null
    path_owned = path.to_string
    rc = trusted(reason: "sqlite3_open_v2 writes opened handle into db_ptr using valid C string path and flags") do
      sqlite3.c_open_v2(path_owned.as_cstr, mut db_ptr, flags, Ffi.null).to_i64
    end
    if rc != 0
      err_msg = if !Ffi.null?(db_ptr)
        msg = trusted(reason: "db_ptr is non-null; extract error message and close failed handle") do
          m = Ffi.from_cstr(sqlite3.c_errmsg(db_ptr))
          sqlite3.c_close_v2(db_ptr)
          m
        end
        msg
      else
        "sqlite3_open_v2 failed with code #{rc}"
      end
      return Err(DbError.of(rc, err_msg))
    end
    ctrl = ctrl_alloc(db_ptr)
    if Ffi.null?(ctrl)
      trusted(reason: "closing sqlite3 handle on ctrl_alloc OOM to prevent handle leak") do
        sqlite3.c_close_v2(db_ptr)
      end
      return Err(DbError.of(7, "sqlite3_open_v2: failed to allocate control block (OOM)"))
    end
    Ok(SqliteDb.new(raw: db_ptr, ctrl: ctrl))
  end

  pub def open(path: StrView) -> Result[SqliteDb, DbError]
    SqliteDb.open_with_flags(path, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE)
  end

  pub def open_readonly(path: StrView) -> Result[SqliteDb, DbError]
    SqliteDb.open_with_flags(path, SQLITE_OPEN_READONLY)
  end

  pub def open_memory -> Result[SqliteDb, DbError]
    SqliteDb.open(":memory:")
  end

  pub def open? -> Bool
    !Ffi.null?(@raw) && ctrl_alive?(@ctrl)
  end

  pub def close!
    if !Ffi.null?(@ctrl)
      ctrl_mark_closed!(@ctrl)
      ctrl_release!(@ctrl)
      @ctrl = Ffi.null
      @raw = Ffi.null
    elsif !Ffi.null?(@raw)
      trusted(reason: "sqlite3_close_v2 closes unguarded handle when ctrl block is absent") do
        sqlite3.c_close_v2(@raw)
      end
      @raw = Ffi.null
    end
  end

  pub def enable_wal! -> Result[Unit, DbError]
    return Err(DbError.of(21, "database is closed")) if Ffi.null?(@raw)
    exec_raw_sql(@raw, "PRAGMA journal_mode=WAL;")
  end

  pub def exec_batch!(sql: StrView) -> Result[Unit, DbError]
    return Err(DbError.of(21, "database is closed")) if Ffi.null?(@raw)
    exec_raw_sql(@raw, sql)
  end

  pub def set_busy_timeout!(ms: Int32) -> Result[Unit, DbError]
    return Err(DbError.of(21, "database is closed")) if Ffi.null?(@raw)
    rc = trusted(reason: "@raw is non-null; configure SQLite busy timeout") do
      sqlite3.c_busy_timeout(@raw, ms).to_i64
    end
    if rc != 0
      Err(DbError.of(rc, db_errmsg(@raw)))
    else
      Ok(Unit)
    end
  end

  pub def changes -> Int64
    return 0 if Ffi.null?(@raw)
    trusted(reason: "@raw is checked non-null before sqlite3_changes") do
      sqlite3.c_changes(@raw).to_i64
    end
  end

  pub def last_insert_rowid -> Int64
    return 0 if Ffi.null?(@raw)
    trusted(reason: "@raw is checked non-null before sqlite3_last_insert_rowid") do
      sqlite3.c_last_insert_rowid(@raw)
    end
  end

  pub def prepare(sql: StrView) -> Result[PreparedStmt, DbError]
    return Err(DbError.of(21, "database is closed")) if Ffi.null?(@raw)
    stmt = Ffi.null
    sql_owned = sql.to_string
    rc = trusted(reason: "@raw is non-null; prepare SQL statement into owned sqlite3_stmt*") do
      sqlite3.c_prepare_v2(@raw, sql_owned.as_cstr, -1_i32, mut stmt, Ffi.null).to_i64
    end
    if rc != 0
      return Err(DbError.of(rc, db_errmsg(@raw)))
    end
    if Ffi.null?(stmt)
      return Err(DbError.of(21, "empty or comment-only SQL statement"))
    end
    ctrl_retain!(@ctrl)
    Ok(PreparedStmt.new(db_raw: @raw, stmt: stmt, ctrl: @ctrl))
  end

  pub def exec_query!(q: SqlQuery) -> Result[Int64, DbError]
    return Err(DbError.of(21, "database is closed")) if Ffi.null?(@raw)
    try validate_query(q)
    stmt = try prepare(q.sql)
    n = q.params.size.to_int
    i = 0
    while i < n
      try stmt.bind_value!(i + 1, clone_sql_value(q.params[i]))
      i += 1
    end
    stmt.exec_step!
  end

  pub def exec!(sql: StrView) -> Result[Int64, DbError]
    exec_query!(SqlQuery.of(sql))
  end

  pub def query_rows!(q: SqlQuery) -> Result[Array[SqliteRow], DbError]
    return Err(DbError.of(21, "database is closed")) if Ffi.null?(@raw)
    try validate_query(q)
    stmt = try prepare(q.sql)
    n = q.params.size.to_int
    i = 0
    while i < n
      try stmt.bind_value!(i + 1, clone_sql_value(q.params[i]))
      i += 1
    end
    rows = Array[SqliteRow].new
    while true
      row_opt = try stmt.step_row!
      if row_opt.none?
        break
      end
      rows.push!(row_opt.unwrap)
    end
    Ok(rows)
  end

  pub def query_sql!(sql: StrView) -> Result[Array[SqliteRow], DbError]
    query_rows!(SqlQuery.of(sql))
  end

  # --- Transaction Helpers ---

  pub def transaction! -> Result[Transaction, DbError]
    return Err(DbError.of(21, "database is closed")) if Ffi.null?(@raw)
    try exec_raw_sql(@raw, "BEGIN TRANSACTION")
    ctrl_retain!(@ctrl)
    Ok(Transaction.new(db_raw: @raw, ctrl: @ctrl, active: true))
  end

  pub def begin! -> Result[Unit, DbError]
    _ = try exec!("BEGIN TRANSACTION")
    Ok(Unit)
  end

  pub def commit! -> Result[Unit, DbError]
    _ = try exec!("COMMIT")
    Ok(Unit)
  end

  pub def rollback! -> Result[Unit, DbError]
    _ = try exec!("ROLLBACK")
    Ok(Unit)
  end
end
