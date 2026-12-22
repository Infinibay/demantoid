# Demantoid Standard Library — Safe SQL Query Builder & RAII SQLite3 Driver
# Features:
#   - Injection-safe parameterized `SqlQuery` (`?` / `$1` placeholders + parameter count validation)
#   - `sql_ident_safe?` identifier validator + Lean 4 verified status/bound kernels
#   - Real `extern_spec("sqlite3", link: "sqlite3")` RAII `SqliteDb` with `impl Drop` (`sqlite3_close`)

module StdSqlite

import std.ffi

# ---------------------------------------------------------------------------
# Lean 4 Verified SQLite Status & Parameter Index Kernels
# ---------------------------------------------------------------------------

pub verified total def sql_is_ok_code?(rc: Int64) -> res: Bool
  ensures res == (rc == 0)

  rc == 0
end

pub verified total def sql_is_row_code?(rc: Int64) -> res: Bool
  ensures res == (rc == 100)

  rc == 100
end

pub verified total def sql_is_done_code?(rc: Int64) -> res: Bool
  ensures res == (rc == 101)

  rc == 101
end

pub verified total def sql_param_index_valid?(idx: Int64, total: Int64) -> res: Bool
  requires total >= 0 && total <= 100000
  ensures  res == (idx >= 1 && idx <= total)

  idx >= 1 && idx <= total
end

# ---------------------------------------------------------------------------
# Safe SQL Identifier & Parameterized Query Builder (0 SQL Injection)
# ---------------------------------------------------------------------------

pub def sql_ident_safe?(ident: Str) -> Bool
  len = ident.size.to_int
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

# Counts `?` and `$N` placeholders outside single-quoted SQL string literals
pub def sql_placeholder_count(sql: Str) -> Int64
  len = sql.size.to_int
  in_sq = false
  count = 0
  max_numbered = 0
  i = 0
  while i < len
    b = sql.byte_at(i)
    if in_sq
      if b == 39_u8
        if i + 1 < len && sql.byte_at(i + 1) == 39_u8
          i += 2
          next
        end
        in_sq = false
      end
      i += 1
    else
      if b == 39_u8
        in_sq = true
        i += 1
      elsif b == 63_u8
        count += 1
        i += 1
      elsif b == 36_u8 && i + 1 < len && sql.byte_at(i + 1) >= 49_u8 && sql.byte_at(i + 1) <= 57_u8
        j = i + 1
        num = 0
        while j < len && sql.byte_at(j) >= 48_u8 && sql.byte_at(j) <= 57_u8
          num = num * 10 + (sql.byte_at(j) - 48_u8).to_i64
          j += 1
        end
        if num > max_numbered
          max_numbered = num
        end
        i = j
      else
        i += 1
      end
    end
  end
  if max_numbered > count then max_numbered else count end
end

pub enum SqlParam = Null | Int(Int64) | Real(Float64) | Text(String)

pub struct SqlQuery
  sql: String
  params: Array[SqlParam]
end

impl SqlQuery
  pub def of(sql: Str) -> SqlQuery
    SqlQuery.new(sql: sql.to_string, params: Array[SqlParam].new)
  end

  pub def bind_int!(val: Int64)
    @params.push!(SqlParam::Int(val))
  end

  pub def bind_real!(val: Float64)
    @params.push!(SqlParam::Real(val))
  end

  pub def bind_text!(val: Str)
    @params.push!(SqlParam::Text(val.to_string))
  end

  pub def bind_null!
    @params.push!(SqlParam::Null)
  end

  pub def param_count -> Int64
    @params.size.to_int
  end

  pub def sql_text -> Str
    @sql.as_str
  end
end

pub def sql_validate_query(q: SqlQuery) -> Result[Bool, String]
  expected = sql_placeholder_count(q.sql)
  actual = q.params.size.to_int
  if expected != actual
    Err("SQL parameter count mismatch: query expects #{expected}, bound #{actual}")
  else
    Ok(true)
  end
end

# ---------------------------------------------------------------------------
# Audited SQLite3 C FFI Bindings (`extern_spec("sqlite3", link: "sqlite3")`)
# ---------------------------------------------------------------------------

extern_spec("sqlite3", link: "sqlite3")
  def c_libversion -> CStr as "sqlite3_libversion"
  def c_open(filename: CStr, mut out_db: RawPtr) -> Int32 as "sqlite3_open"
  def c_close(db: RawPtr) -> Int32 as "sqlite3_close"
  def c_errmsg(db: RawPtr) -> CStr as "sqlite3_errmsg"
  def c_changes(db: RawPtr) -> Int32 as "sqlite3_changes"
  def c_last_insert_rowid(db: RawPtr) -> Int64 as "sqlite3_last_insert_rowid"
  def c_prepare_v2(db: RawPtr, sql: CStr, n_byte: Int32, mut out_stmt: RawPtr, tail: RawPtr) -> Int32 as "sqlite3_prepare_v2"
  def c_step(stmt: RawPtr) -> Int32 as "sqlite3_step"
  def c_finalize(stmt: RawPtr) -> Int32 as "sqlite3_finalize"
  def c_bind_null(stmt: RawPtr, idx: UInt32) -> Int32 as "sqlite3_bind_null"
  def c_bind_int64(stmt: RawPtr, idx: UInt32, val: Int64) -> Int32 as "sqlite3_bind_int64"
  def c_bind_double(stmt: RawPtr, idx: UInt32, val: Float64) -> Int32 as "sqlite3_bind_double"
  def c_bind_text(stmt: RawPtr, idx: UInt32, text: CStr, n_bytes: Int32, destructor: Int64) -> Int32 as "sqlite3_bind_text"
  def c_column_count(stmt: RawPtr) -> Int32 as "sqlite3_column_count"
  def c_column_type(stmt: RawPtr, col: UInt32) -> Int32 as "sqlite3_column_type"
  def c_column_name(stmt: RawPtr, col: UInt32) -> CStr as "sqlite3_column_name"
  def c_column_text(stmt: RawPtr, col: UInt32) -> CStr as "sqlite3_column_text"
  def c_column_int64(stmt: RawPtr, col: UInt32) -> Int64 as "sqlite3_column_int64"
  def c_column_double(stmt: RawPtr, col: UInt32) -> Float64 as "sqlite3_column_double"
end

pub def sql_libversion -> String
  trusted(reason: "sqlite3_libversion returns a static NUL-terminated library version string") do
    ffi_from_cstr(sqlite3.c_libversion)
  end
end

# ---------------------------------------------------------------------------
# Result Row Wrapper
# ---------------------------------------------------------------------------

pub struct SqliteRow
  cols: Array[String]
  values: Array[String]
end

impl SqliteRow
  pub def col_count -> Int64
    @cols.size.to_int
  end

  pub def get(idx: Int64) -> Option[String]
    if idx < 0 || idx >= @values.size.to_int
      None
    else
      Some(@values[idx].to_string)
    end
  end

  pub def get_by_name(name: Str) -> Option[String]
    n = @cols.size.to_int
    i = 0
    while i < n
      if @cols[i] == name
        return Some(@values[i].to_string)
      end
      i += 1
    end
    None
  end

  pub def get_i64(idx: Int64, fallback: Int64) -> Int64
    if idx < 0 || idx >= @values.size.to_int
      fallback
    else
      @values[idx].to_i64
    end
  end
end

# ---------------------------------------------------------------------------
# RAII SqliteDb Handle (`impl Drop` guarantees deterministic `sqlite3_close`)
# ---------------------------------------------------------------------------

def sql_bind_params_to_stmt(stmt: RawPtr, params: Array[SqlParam]) -> Int64
  n = params.size.to_int
  i = 0
  while i < n
    p_idx = (i + 1).to_u32
    rc = match params[i]
      when SqlParam::Null
        trusted(reason: "stmt is a valid prepared sqlite3_stmt* and p_idx is 1-based") do
          sqlite3.c_bind_null(stmt, p_idx).to_i64
        end
      when SqlParam::Int(v)
        trusted(reason: "stmt is a valid prepared sqlite3_stmt* and p_idx is 1-based") do
          sqlite3.c_bind_int64(stmt, p_idx, v).to_i64
        end
      when SqlParam::Real(v)
        trusted(reason: "stmt is a valid prepared sqlite3_stmt* and p_idx is 1-based") do
          sqlite3.c_bind_double(stmt, p_idx, v).to_i64
        end
      when SqlParam::Text(s)
        trusted(reason: "SQLITE_TRANSIENT (-1) instructs SQLite to copy the NUL-terminated text immediately") do
          sqlite3.c_bind_text(stmt, p_idx, s.as_cstr, -1_i32, -1).to_i64
        end
    end
    return rc if !sql_is_ok_code?(rc)
    i += 1
  end
  0
end

pub struct SqliteDb
  raw: RawPtr
end

impl Drop for SqliteDb
  def drop!
    close!
  end
end

impl SqliteDb
  pub def open(path: Str) -> Result[SqliteDb, String]
    db_ptr = ffi_null
    rc = trusted(reason: "sqlite3_open writes the opened handle into db_ptr using a valid C string path") do
      sqlite3.c_open(path.as_cstr, mut db_ptr).to_i64
    end
    if !sql_is_ok_code?(rc)
      err_msg = if !ffi_null?(db_ptr)
        msg = trusted(reason: "db_ptr is non-null; extract error message and close failed handle") do
          m = ffi_from_cstr(sqlite3.c_errmsg(db_ptr))
          sqlite3.c_close(db_ptr)
          m
        end
        msg
      else
        "sqlite3_open failed with code #{rc}"
      end
      return Err(err_msg)
    end
    Ok(SqliteDb.new(raw: db_ptr))
  end

  pub def open? -> Bool
    !ffi_null?(@raw)
  end

  pub def close!
    if !ffi_null?(@raw)
      trusted(reason: "sqlite3_close releases the owned sqlite3* handle exactly once") do
        sqlite3.c_close(@raw)
      end
      @raw = ffi_null
    end
  end

  def last_error -> String
    return "database is closed" if ffi_null?(@raw)
    trusted(reason: "@raw is non-null; sqlite3_errmsg returns a valid NUL-terminated C string") do
      ffi_from_cstr(sqlite3.c_errmsg(@raw))
    end
  end

  pub def changes -> Int64
    return 0 if ffi_null?(@raw)
    trusted(reason: "@raw is checked non-null before sqlite3_changes") do
      sqlite3.c_changes(@raw).to_i64
    end
  end

  pub def last_insert_rowid -> Int64
    return 0 if ffi_null?(@raw)
    trusted(reason: "@raw is checked non-null before sqlite3_last_insert_rowid") do
      sqlite3.c_last_insert_rowid(@raw)
    end
  end

  pub def exec_query!(q: SqlQuery) -> Result[Int64, String]
    return Err("database is closed") if ffi_null?(@raw)
    _v = try sql_validate_query(q)

    stmt = ffi_null
    rc = trusted(reason: "@raw is non-null; prepare SQL statement into stmt") do
      sqlite3.c_prepare_v2(@raw, q.sql.as_cstr, -1_i32, mut stmt, ffi_null).to_i64
    end
    return Err(last_error) if !sql_is_ok_code?(rc)

    bind_rc = sql_bind_params_to_stmt(stmt, q.params)
    if !sql_is_ok_code?(bind_rc)
      err = last_error
      trusted(reason: "finalize prepared statement on bind error") do
        sqlite3.c_finalize(stmt)
      end
      return Err(err)
    end

    step_rc = trusted(reason: "step prepared sqlite3_stmt* to completion") do
      sqlite3.c_step(stmt).to_i64
    end
    trusted(reason: "always finalize sqlite3_stmt* after stepping") do
      sqlite3.c_finalize(stmt)
    end
    if !sql_is_done_code?(step_rc) && !sql_is_row_code?(step_rc)
      return Err(last_error)
    end
    Ok(changes)
  end

  pub def exec!(sql: Str) -> Result[Int64, String]
    exec_query!(SqlQuery.of(sql))
  end

  pub def query_rows!(q: SqlQuery) -> Result[Array[SqliteRow], String]
    return Err("database is closed") if ffi_null?(@raw)
    _v = try sql_validate_query(q)

    stmt = ffi_null
    rc = trusted(reason: "@raw is non-null; prepare SELECT statement into stmt") do
      sqlite3.c_prepare_v2(@raw, q.sql.as_cstr, -1_i32, mut stmt, ffi_null).to_i64
    end
    return Err(last_error) if !sql_is_ok_code?(rc)

    bind_rc = sql_bind_params_to_stmt(stmt, q.params)
    if !sql_is_ok_code?(bind_rc)
      err = last_error
      trusted(reason: "finalize prepared statement on bind error") do
        sqlite3.c_finalize(stmt)
      end
      return Err(err)
    end

    rows = Array[SqliteRow].new
    col_cnt = trusted(reason: "stmt is valid; query column count") do
      sqlite3.c_column_count(stmt).to_i64
    end

    while true
      step_rc = trusted(reason: "advance prepared sqlite3_stmt* to next row") do
        sqlite3.c_step(stmt).to_i64
      end
      if sql_is_row_code?(step_rc)
        cnames = Array[String].with_capacity(col_cnt)
        cvals = Array[String].with_capacity(col_cnt)
        c = 0
        while c < col_cnt
          cu = c.to_u32
          cname = trusted(reason: "cu < col_cnt; sqlite3_column_name returns valid C string") do
            ffi_from_cstr(sqlite3.c_column_name(stmt, cu))
          end
          ctype = trusted(reason: "cu < col_cnt; sqlite3_column_type inspects column storage class") do
            sqlite3.c_column_type(stmt, cu).to_i64
          end
          cval = if ctype == 5
            "NULL"
          else
            trusted(reason: "cu < col_cnt and non-NULL; sqlite3_column_text returns UTF-8 C string") do
              ffi_from_cstr(sqlite3.c_column_text(stmt, cu))
            end
          end
          cnames.push!(cname)
          cvals.push!(cval)
          c += 1
        end
        rows.push!(SqliteRow.new(cols: take cnames, values: take cvals))
      elsif sql_is_done_code?(step_rc)
        break
      else
        err = last_error
        trusted(reason: "finalize statement on step error") do
          sqlite3.c_finalize(stmt)
        end
        return Err(err)
      end
    end

    trusted(reason: "finalize statement after reading all rows") do
      sqlite3.c_finalize(stmt)
    end
    Ok(rows)
  end

  pub def query_sql!(sql: Str) -> Result[Array[SqliteRow], String]
    query_rows!(SqlQuery.of(sql))
  end
end
