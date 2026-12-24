# Demantoid Standard Library — Unified Structured Error Hierarchy
# Portable errno-to-IoErrorKind mapping via dm_rt + ParseError, NetError, TlsError, CryptoError, DbError.

module StdError

import std.prelude

extern_spec("dm_rt")
  def rt_errno_to_kind(err: Int32) -> res: Int32 as "dm_os_errno_to_kind"
    ensures res >= 0_i32 && res <= 16_i32
  end
  def rt_strerror(mut out: String, err: Int32) as "dm_sys_strerror"
end

# ============================================================
# Formally Verified Error Kind Code Bounds
# ============================================================

pub verified total def io_error_kind_code(kind_ord: Int64) -> res: Int64
  ensures res >= 0 && res <= 16

  if kind_ord < 0 || kind_ord > 16
    0
  else
    kind_ord
  end
end

# ============================================================
# 1. IoError (Portable Filesystem, OS, Process & Socket Errors)
# ============================================================

pub enum IoErrorKind = Other | NotFound | PermissionDenied | AlreadyExists | WouldBlock | Interrupted | BrokenPipe | TimedOut | InvalidInput | IsADirectory | NotADirectory | DirectoryNotEmpty | UnexpectedEof | ConnectionRefused | ConnectionReset | AddrInUse | Unsupported

pub struct IoError
  kind: IoErrorKind
  os_code: Int32
  detail: String
end

impl Error for IoError
  pub def message -> StrView
    @detail
  end

  pub def code -> Int64
    @os_code.to_i64
  end
end

impl Printable for IoError
  pub def to_s -> String
    if @os_code != 0_i32
      "IoError(#{@os_code}): #{@detail}"
    else
      "IoError: #{@detail}"
    end
  end
end

impl IoError
  pub def new_kind(kind: IoErrorKind, detail: StrView) -> IoError
    IoError.new(kind: kind, os_code: 0_i32, detail: detail.to_string)
  end

  pub def invalid(detail: StrView) -> IoError
    IoError.new(kind: IoErrorKind::InvalidInput, os_code: 0_i32, detail: detail.to_string)
  end

  pub def unexpected_eof(detail: StrView) -> IoError
    IoError.new(kind: IoErrorKind::UnexpectedEof, os_code: 0_i32, detail: detail.to_string)
  end

  pub def unsupported(detail: StrView) -> IoError
    IoError.new(kind: IoErrorKind::Unsupported, os_code: 0_i32, detail: detail.to_string)
  end

  pub def other(detail: StrView) -> IoError
    IoError.new(kind: IoErrorKind::Other, os_code: 0_i32, detail: detail.to_string)
  end

  pub def from_errno(err: Int32) -> IoError
    pos = if err == -2147483648_i32
      2147483647_i32
    elsif err < 0_i32
      0_i32 - err
    else
      err
    end
    ktag = trusted(reason: "dm_os_errno_to_kind maps OS errno via C <errno.h> macros") do
      dm_rt.rt_errno_to_kind(pos)
    end
    msg = ""
    trusted(reason: "dm_sys_strerror fills owned String via thread-safe strerror_r") do
      dm_rt.rt_strerror(mut msg, pos)
    end
    IoError.new(kind: kind_from_tag(ktag), os_code: pos, detail: msg)
  end

  pub def from_errno_ctx(err: Int32, context: StrView) -> IoError
    base = IoError.from_errno(err)
    IoError.new(kind: base.kind, os_code: base.os_code, detail: "#{context}: #{base.detail}")
  end

  pub def not_found? -> Bool
    match @kind
      when IoErrorKind::NotFound then true
      when _ then false
    end
  end

  pub def permission_denied? -> Bool
    match @kind
      when IoErrorKind::PermissionDenied then true
      when _ then false
    end
  end

  pub def already_exists? -> Bool
    match @kind
      when IoErrorKind::AlreadyExists then true
      when _ then false
    end
  end

  pub def would_block? -> Bool
    match @kind
      when IoErrorKind::WouldBlock then true
      when _ then false
    end
  end

  pub def timed_out? -> Bool
    match @kind
      when IoErrorKind::TimedOut then true
      when _ then false
    end
  end

  pub def unexpected_eof? -> Bool
    match @kind
      when IoErrorKind::UnexpectedEof then true
      when _ then false
    end
  end
end

def kind_from_tag(tag: Int32) -> IoErrorKind
  if tag == 1_i32
    IoErrorKind::NotFound
  elsif tag == 2_i32
    IoErrorKind::PermissionDenied
  elsif tag == 3_i32
    IoErrorKind::AlreadyExists
  elsif tag == 4_i32
    IoErrorKind::WouldBlock
  elsif tag == 5_i32
    IoErrorKind::Interrupted
  elsif tag == 6_i32
    IoErrorKind::BrokenPipe
  elsif tag == 7_i32
    IoErrorKind::TimedOut
  elsif tag == 8_i32
    IoErrorKind::InvalidInput
  elsif tag == 9_i32
    IoErrorKind::IsADirectory
  elsif tag == 10_i32
    IoErrorKind::NotADirectory
  elsif tag == 11_i32
    IoErrorKind::DirectoryNotEmpty
  elsif tag == 12_i32
    IoErrorKind::UnexpectedEof
  elsif tag == 13_i32
    IoErrorKind::ConnectionRefused
  elsif tag == 14_i32
    IoErrorKind::ConnectionReset
  elsif tag == 15_i32
    IoErrorKind::AddrInUse
  elsif tag == 16_i32
    IoErrorKind::Unsupported
  else
    IoErrorKind::Other
  end
end

# ============================================================
# 2. ParseError (JSON, TOML, YAML, CSV, URL, HTTP, Time, Regex)
# ============================================================

pub struct ParseError
  offset: Int64
  line: Int64
  col: Int64
  detail: String
end

impl Error for ParseError
  pub def message -> StrView
    @detail
  end

  pub def code -> Int64
    @offset
  end
end

impl Printable for ParseError
  pub def to_s -> String
    if @line > 0
      "ParseError(#{@line}:#{@col}, byte #{@offset}): #{@detail}"
    else
      "ParseError(byte #{@offset}): #{@detail}"
    end
  end
end

impl ParseError
  pub def at(offset: Int64, detail: StrView) -> ParseError
    ParseError.new(offset: offset, line: 0, col: 0, detail: detail.to_string)
  end

  pub def at_src(src: StrView, offset: Int64, detail: StrView) -> ParseError
    n = src.size
    lim = if offset < 0 then 0 elsif offset > n then n else offset end
    line = 1
    col = 1
    i = 0
    while i < lim
      if src.byte_at(i) == 10_u8
        line += 1
        col = 1
      else
        col += 1
      end
      i += 1
    end
    ParseError.new(offset: lim, line: line, col: col, detail: detail.to_string)
  end

  pub def simple(detail: StrView) -> ParseError
    ParseError.new(offset: 0, line: 0, col: 0, detail: detail.to_string)
  end
end

# ============================================================
# 3. Domain-Specific Errors (Net, Crypto, TLS, Database)
# ============================================================

pub enum NetErrorKind = Other | ConnectionRefused | ConnectionReset | TimedOut | AddrInUse | AddrNotAvailable | DnsResolution | BrokenPipe | InvalidAddress | WouldBlock

pub struct NetError
  kind: NetErrorKind
  os_code: Int32
  detail: String
end

impl Error for NetError
  pub def message -> StrView
    @detail
  end

  pub def code -> Int64
    @os_code.to_i64
  end
end

impl Printable for NetError
  pub def to_s -> String
    if @os_code != 0_i32
      "NetError(#{@os_code}): #{@detail}"
    else
      "NetError: #{@detail}"
    end
  end
end

impl NetError
  pub def of(detail: StrView) -> NetError
    NetError.new(kind: NetErrorKind::Other, os_code: 0_i32, detail: detail.to_string)
  end

  pub def new_kind(kind: NetErrorKind, detail: StrView) -> NetError
    NetError.new(kind: kind, os_code: 0_i32, detail: detail.to_string)
  end

  pub def with_code(kind: NetErrorKind, code: Int32, detail: StrView) -> NetError
    NetError.new(kind: kind, os_code: code, detail: detail.to_string)
  end

  pub def from_io(err: IoError) -> NetError
    nk = match err.kind
      when IoErrorKind::ConnectionRefused then NetErrorKind::ConnectionRefused
      when IoErrorKind::ConnectionReset then NetErrorKind::ConnectionReset
      when IoErrorKind::TimedOut then NetErrorKind::TimedOut
      when IoErrorKind::AddrInUse then NetErrorKind::AddrInUse
      when IoErrorKind::BrokenPipe then NetErrorKind::BrokenPipe
      when IoErrorKind::WouldBlock then NetErrorKind::WouldBlock
      when IoErrorKind::InvalidInput then NetErrorKind::InvalidAddress
      when _ then NetErrorKind::Other
    end
    NetError.new(kind: nk, os_code: err.os_code, detail: err.detail.clone)
  end

  pub def timed_out? -> Bool
    match @kind
      when NetErrorKind::TimedOut then true
      when _ then false
    end
  end

  pub def refused? -> Bool
    match @kind
      when NetErrorKind::ConnectionRefused then true
      when _ then false
    end
  end

  pub def dns_failed? -> Bool
    match @kind
      when NetErrorKind::DnsResolution then true
      when _ then false
    end
  end
end

pub enum CryptoErrorKind = Other | InvalidKey | InvalidNonce | InvalidTag | AuthFailed | InvalidLength | InvalidInput | WeakKey | EntropyUnavailable

pub struct CryptoError
  kind: CryptoErrorKind
  detail: String
end

impl Error for CryptoError
  pub def message -> StrView
    @detail
  end

  pub def code -> Int64
    match @kind
      when CryptoErrorKind::InvalidKey then 1
      when CryptoErrorKind::InvalidNonce then 2
      when CryptoErrorKind::InvalidTag then 3
      when CryptoErrorKind::AuthFailed then 4
      when CryptoErrorKind::InvalidLength then 5
      when CryptoErrorKind::InvalidInput then 6
      when CryptoErrorKind::WeakKey then 7
      when CryptoErrorKind::EntropyUnavailable then 8
      when _ then -1
    end
  end
end

impl Printable for CryptoError
  pub def to_s -> String
    "CryptoError: #{@detail}"
  end
end

impl CryptoError
  pub def of(detail: StrView) -> CryptoError
    CryptoError.new(kind: CryptoErrorKind::Other, detail: detail.to_string)
  end

  pub def new_kind(kind: CryptoErrorKind, detail: StrView) -> CryptoError
    CryptoError.new(kind: kind, detail: detail.to_string)
  end

  pub def auth_failed(detail: StrView) -> CryptoError
    CryptoError.new(kind: CryptoErrorKind::AuthFailed, detail: detail.to_string)
  end

  pub def invalid_input(detail: StrView) -> CryptoError
    CryptoError.new(kind: CryptoErrorKind::InvalidInput, detail: detail.to_string)
  end

  pub def weak_key(detail: StrView) -> CryptoError
    CryptoError.new(kind: CryptoErrorKind::WeakKey, detail: detail.to_string)
  end

  pub def entropy_unavailable(detail: StrView) -> CryptoError
    CryptoError.new(kind: CryptoErrorKind::EntropyUnavailable, detail: detail.to_string)
  end

  pub def auth_failed? -> Bool
    match @kind
      when CryptoErrorKind::AuthFailed then true
      when CryptoErrorKind::InvalidTag then true
      when _ then false
    end
  end

  pub def weak_key? -> Bool
    match @kind
      when CryptoErrorKind::WeakKey then true
      when _ then false
    end
  end

  pub def entropy_unavailable? -> Bool
    match @kind
      when CryptoErrorKind::EntropyUnavailable then true
      when _ then false
    end
  end
end

pub struct TlsError
  os_code: Int64
  detail: String
end

impl Error for TlsError
  pub def message -> StrView
    @detail
  end

  pub def code -> Int64
    @os_code
  end
end

impl Printable for TlsError
  pub def to_s -> String
    "TlsError(#{@os_code}): #{@detail}"
  end
end

impl TlsError
  pub def of(detail: StrView) -> TlsError
    TlsError.new(os_code: -1, detail: detail.to_string)
  end

  pub def with_code(code: Int64, detail: StrView) -> TlsError
    TlsError.new(os_code: code, detail: detail.to_string)
  end
end

pub struct DbError
  sqlite_code: Int64
  detail: String
end

impl Error for DbError
  pub def message -> StrView
    @detail
  end

  pub def code -> Int64
    @sqlite_code
  end
end

impl Printable for DbError
  pub def to_s -> String
    "DbError(#{@sqlite_code}): #{@detail}"
  end
end

impl DbError
  pub def of(code: Int64, detail: StrView) -> DbError
    DbError.new(sqlite_code: code, detail: detail.to_string)
  end
end
