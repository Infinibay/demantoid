# Demantoid Standard Library — Demantoid Native Dynamic Library (DLLD) Loader
#
# Opens `.so` / `.dylib` / `.dll` dynamic libraries compiled with `--shared --dm-abi`,
# decodes and validates the embedded `DMMETA v1` binary metadata section, enforces
# `no_alloc`, `--verified`, capability, `specs_hash`, and `abi_hash` policies, and
# resolves verified Demantoid symbol pointers for `Ffi.call[Ret](fp, ...)`.

module StdOsDynlib

import std.prelude
import std.os.ffi

pub const CAP_NONE: UInt64 = 0
pub const CAP_FS: UInt64 = 1
pub const CAP_NET: UInt64 = 2
pub const CAP_PROC: UInt64 = 4
pub const CAP_ENV: UInt64 = 8
pub const CAP_FFI: UInt64 = 16
pub const CAP_UNSAFE: UInt64 = 32
pub const CAP_GPU: UInt64 = 64
pub const CAP_SYNC: UInt64 = 128
pub const CAP_ALL: UInt64 = 255

pub const FLAG_NO_ALLOC: UInt32 = 1
pub const FLAG_FREESTANDING: UInt32 = 2
pub const FLAG_VERIFIED_ALL: UInt32 = 4

pub const FN_FLAG_VERIFIED: UInt32 = 1
pub const FN_FLAG_TOTAL: UInt32 = 2
pub const FN_FLAG_NO_ALLOC: UInt32 = 16
pub const FN_FLAG_IS_METHOD: UInt32 = 32

pub enum ParamMode = Borrow | Mut | Take | View | Unknown

extern_spec("dm_rt", allocator: :dme)
  def dl_rt_open(borrows path: CStr) -> RawPtr as "dm_rt_dynlib_open"
  def dl_rt_close(handle: RawPtr) as "dm_rt_dynlib_close"
  def dl_rt_last_error(out_len: RawPtr) -> RawPtr as "dm_rt_dynlib_last_error"
  def dl_rt_verify_policy(
    handle: RawPtr,
    require_no_alloc: UInt8,
    require_verified_all: UInt8,
    allowed_caps: UInt64,
    borrows expected_specs_hash: CStr,
    borrows expected_abi_hash: CStr
  ) -> Int32 as "dm_rt_dynlib_verify_policy"
  def dl_rt_abi_version(handle: RawPtr) -> UInt32 as "dm_rt_dynlib_abi_version"
  def dl_rt_flags(handle: RawPtr) -> UInt32 as "dm_rt_dynlib_flags"
  def dl_rt_capabilities(handle: RawPtr) -> UInt64 as "dm_rt_dynlib_capabilities"
  def dl_rt_module_name(handle: RawPtr, out_len: RawPtr) -> RawPtr as "dm_rt_dynlib_module_name"
  def dl_rt_abi_hash(handle: RawPtr, out_len: RawPtr) -> RawPtr as "dm_rt_dynlib_abi_hash"
  def dl_rt_specs_hash(handle: RawPtr, out_len: RawPtr) -> RawPtr as "dm_rt_dynlib_specs_hash"
  def dl_rt_target_triple(handle: RawPtr, out_len: RawPtr) -> RawPtr as "dm_rt_dynlib_target_triple"
  def dl_rt_symbol_count(handle: RawPtr) -> Size as "dm_rt_dynlib_symbol_count"
  def dl_rt_find_symbol(handle: RawPtr, borrows name: CStr) -> Int64 as "dm_rt_dynlib_find_symbol"
  def dl_rt_symbol_name(handle: RawPtr, idx: Size, out_len: RawPtr) -> RawPtr as "dm_rt_dynlib_symbol_name"
  def dl_rt_symbol_flags(handle: RawPtr, idx: Size) -> UInt32 as "dm_rt_dynlib_symbol_flags"
  def dl_rt_symbol_param_count(handle: RawPtr, idx: Size) -> Size as "dm_rt_dynlib_symbol_param_count"
  def dl_rt_symbol_param_mode(handle: RawPtr, idx: Size, param_idx: Size) -> UInt8 as "dm_rt_dynlib_symbol_param_mode"
  def dl_rt_symbol_param_is_linear(handle: RawPtr, idx: Size, param_idx: Size) -> UInt8 as "dm_rt_dynlib_symbol_param_is_linear"
  def dl_rt_symbol_ret_is_linear(handle: RawPtr, idx: Size) -> UInt8 as "dm_rt_dynlib_symbol_ret_is_linear"
  def dl_rt_resolve_ptr(handle: RawPtr, idx: Size) -> RawPtr as "dm_rt_dynlib_resolve_ptr"
end

pub verified total def param_mode_from_u8(code: UInt8) -> ParamMode
  if code == 0_u8
    ParamMode::Borrow
  elsif code == 1_u8
    ParamMode::Mut
  elsif code == 2_u8
    ParamMode::Take
  elsif code == 3_u8
    ParamMode::View
  else
    ParamMode::Unknown
  end
end

pub struct DynLibPolicy
  require_no_alloc: Bool
  require_verified: Bool
  allowed_caps: UInt64
  expected_specs_hash: String
  expected_abi_hash: String
end

impl DynLibPolicy
  pub def permissive -> DynLibPolicy
    DynLibPolicy.new(
      require_no_alloc: false,
      require_verified: false,
      allowed_caps: CAP_ALL,
      expected_specs_hash: "",
      expected_abi_hash: ""
    )
  end

  pub def strict_pure(specs_hash: StrView) -> DynLibPolicy
    DynLibPolicy.new(
      require_no_alloc: true,
      require_verified: true,
      allowed_caps: CAP_NONE,
      expected_specs_hash: specs_hash.to_string,
      expected_abi_hash: ""
    )
  end
end

def read_rt_error -> String
  trusted(reason: "read thread-local DynLib error string via RAII DmeRawBuf length slot") do
    slot = ffi.DmeRawBuf.alloc(8_u64) or return "dynlib error"
    p = dm_rt.dl_rt_last_error(slot.ptr)
    n = ffi.read_u64(slot.ptr, 0_u64)
    if Ffi.null?(p) || n == 0_u64
      "unknown dynlib error"
    else
      Ffi.string_from_ptr(p, n.to_size)
    end
  end
end

pub struct DynLib
  handle: RawPtr
end

impl Drop for DynLib
  def drop!
    if !Ffi.null?(@handle)
      trusted(reason: "close OS dynamic library handle on Drop") do
        dm_rt.dl_rt_close(@handle)
      end
      @handle = Ffi.null
    end
  end
end

impl DynLib
  pub def open(path: StrView) -> Result[DynLib, String]
    path_owned = path.to_string
    h = trusted(reason: "open Demantoid shared library and decode embedded DMMETA v1") do
      dm_rt.dl_rt_open(path_owned.as_cstr)
    end
    if Ffi.null?(h)
      Err(read_rt_error())
    else
      Ok(DynLib.new(handle: h))
    end
  end

  pub def open_with_policy(path: StrView, policy: DynLibPolicy) -> Result[DynLib, String]
    lib = try DynLib.open(path)
    req_na: UInt8 = if policy.require_no_alloc
      1_u8
    else
      0_u8
    end
    req_vf: UInt8 = if policy.require_verified
      1_u8
    else
      0_u8
    end
    rc = trusted(reason: "validate loaded DMMETA against caller DynLibPolicy") do
      dm_rt.dl_rt_verify_policy(
        lib.handle,
        req_na,
        req_vf,
        policy.allowed_caps,
        policy.expected_specs_hash.as_cstr,
        policy.expected_abi_hash.as_cstr
      )
    end
    if rc != 0_i32
      msg = read_rt_error()
      lib.close!
      Err(msg)
    else
      Ok(lib)
    end
  end

  pub def close!
    if !Ffi.null?(@handle)
      trusted(reason: "explicitly close OS dynamic library handle") do
        dm_rt.dl_rt_close(@handle)
      end
      @handle = Ffi.null
    end
  end

  pub def abi_version -> UInt32
    trusted(reason: "read decoded DMMETA ABI version") do
      dm_rt.dl_rt_abi_version(@handle)
    end
  end

  pub def no_alloc? -> Bool
    f = trusted(reason: "read decoded DMMETA flags") do
      dm_rt.dl_rt_flags(@handle)
    end
    (f & FLAG_NO_ALLOC) != 0_u32
  end

  pub def verified_all? -> Bool
    f = trusted(reason: "read decoded DMMETA flags") do
      dm_rt.dl_rt_flags(@handle)
    end
    (f & FLAG_VERIFIED_ALL) != 0_u32
  end

  pub def capabilities -> UInt64
    trusted(reason: "read decoded DMMETA capability bitmask") do
      dm_rt.dl_rt_capabilities(@handle)
    end
  end

  pub def module_name -> String
    trusted(reason: "read decoded DMMETA module_name string") do
      slot = ffi.DmeRawBuf.alloc(8_u64) or return ""
      p = dm_rt.dl_rt_module_name(@handle, slot.ptr)
      n = ffi.read_u64(slot.ptr, 0_u64)
      Ffi.string_from_ptr(p, n.to_size)
    end
  end

  pub def abi_hash -> String
    trusted(reason: "read decoded DMMETA abi_hash string") do
      slot = ffi.DmeRawBuf.alloc(8_u64) or return ""
      p = dm_rt.dl_rt_abi_hash(@handle, slot.ptr)
      n = ffi.read_u64(slot.ptr, 0_u64)
      Ffi.string_from_ptr(p, n.to_size)
    end
  end

  pub def specs_hash -> String
    trusted(reason: "read decoded DMMETA specs_hash string") do
      slot = ffi.DmeRawBuf.alloc(8_u64) or return ""
      p = dm_rt.dl_rt_specs_hash(@handle, slot.ptr)
      n = ffi.read_u64(slot.ptr, 0_u64)
      Ffi.string_from_ptr(p, n.to_size)
    end
  end

  pub def symbol_count -> Size
    trusted(reason: "read decoded DMMETA symbol count") do
      dm_rt.dl_rt_symbol_count(@handle)
    end
  end

  pub def find_symbol(name: StrView) -> Int64?
    owned = name.to_string
    idx = trusted(reason: "find symbol index by Demantoid or exported name") do
      dm_rt.dl_rt_find_symbol(@handle, owned.as_cstr)
    end
    if idx < 0
      nil
    else
      idx
    end
  end

  pub def symbol_verified?(idx: Size) -> Bool
    f = trusted(reason: "read decoded DMMETA symbol flags") do
      dm_rt.dl_rt_symbol_flags(@handle, idx)
    end
    (f & FN_FLAG_VERIFIED) != 0_u32
  end

  pub def symbol_param_count(idx: Size) -> Size
    trusted(reason: "read decoded DMMETA symbol parameter count") do
      dm_rt.dl_rt_symbol_param_count(@handle, idx)
    end
  end

  pub def symbol_param_mode(idx: Size, param_idx: Size) -> ParamMode
    code = trusted(reason: "read decoded DMMETA parameter MVS ownership mode") do
      dm_rt.dl_rt_symbol_param_mode(@handle, idx, param_idx)
    end
    param_mode_from_u8(code)
  end

  pub def symbol_param_linear?(idx: Size, param_idx: Size) -> Bool
    v = trusted(reason: "read decoded DMMETA parameter linear flag") do
      dm_rt.dl_rt_symbol_param_is_linear(@handle, idx, param_idx)
    end
    v != 0_u8
  end

  pub def symbol_ret_linear?(idx: Size) -> Bool
    v = trusted(reason: "read decoded DMMETA return linear flag") do
      dm_rt.dl_rt_symbol_ret_is_linear(@handle, idx)
    end
    v != 0_u8
  end

  pub def resolve_ptr(name: StrView) -> Result[RawPtr, String]
    idx_i64 = self.find_symbol(name) ?? -1
    if idx_i64 < 0
      return Err("symbol not found in DMMETA table")
    end
    p = trusted(reason: "resolve verified exported symbol address via dlsym/GetProcAddress") do
      dm_rt.dl_rt_resolve_ptr(@handle, idx_i64.to_size)
    end
    if Ffi.null?(p)
      Err(read_rt_error())
    else
      Ok(p)
    end
  end
end
