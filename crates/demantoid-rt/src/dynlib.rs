//! Cross-platform Demantoid Native Dynamic Library (DLLD) runtime loader.
//!
//! Opens `.so` / `.dylib` / `.dll` libraries, resolves `@__dm_abi_descriptor`,
//! decodes the embedded `DMMETA v1` binary metadata section, enforces security
//! and verification policies (`no_alloc`, `verified_all`, capabilities,
//! `specs_hash`, `abi_hash`), and resolves verified Demantoid symbol pointers.

use core::cell::RefCell;
use core::ffi::{c_char, c_int, c_void, CStr};
use core::ptr;
use std::ffi::CString;

const DM_META_MAGIC: &[u8; 8] = b"DMMETA\x01\x00";
const DM_ABI_VERSION: u32 = 1;

const DM_FLAG_NO_ALLOC: u32 = 1 << 0;
const DM_FLAG_VERIFIED_ALL: u32 = 1 << 2;

#[cfg(unix)]
extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dlerror() -> *const c_char;
}

#[cfg(unix)]
const RTLD_NOW: c_int = 2;

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryA(lp_lib_file_name: *const c_char) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
    fn FreeLibrary(h_module: *mut c_void) -> c_int;
}

thread_local! {
    static LAST_ERR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn set_last_error(msg: impl Into<String>) {
    LAST_ERR.with(|cell| {
        *cell.borrow_mut() = msg.into();
    });
}

struct RtDmParam {
    mode: u8,
    is_linear: bool,
}

struct RtDmSymbol {
    exported_sym: String,
    qualified_name: String,
    fn_flags: u32,
    params: Vec<RtDmParam>,
    ret_is_linear: bool,
}

struct RtDmMeta {
    abi_version: u32,
    flags: u32,
    capabilities: u64,
    abi_hash: String,
    specs_hash: String,
    target_triple: String,
    module_name: String,
    symbols: Vec<RtDmSymbol>,
}

struct LoadedDynLib {
    os_handle: *mut c_void,
    meta: RtDmMeta,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_exact(&mut self, n: usize) -> Result<&'a [u8], &'static str> {
        let end = self.pos.checked_add(n).ok_or("DMMETA offset overflow")?;
        let slice = self
            .data
            .get(self.pos..end)
            .ok_or("truncated DMMETA payload")?;
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, &'static str> {
        Ok(self.read_exact(1)?[0])
    }

    fn read_u32(&mut self) -> Result<u32, &'static str> {
        let b = self.read_exact(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_u64(&mut self) -> Result<u64, &'static str> {
        let b = self.read_exact(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_str(&mut self) -> Result<String, &'static str> {
        let len = self.read_u32()? as usize;
        let b = self.read_exact(len)?;
        std::str::from_utf8(b)
            .map(str::to_string)
            .map_err(|_| "invalid UTF-8 in DMMETA")
    }

    fn skip_str(&mut self) -> Result<(), &'static str> {
        let len = self.read_u32()? as usize;
        let _ = self.read_exact(len)?;
        Ok(())
    }
}

fn decode_dm_meta(bytes: &[u8]) -> Result<RtDmMeta, String> {
    if bytes.len() < DM_META_MAGIC.len() || &bytes[..8] != DM_META_MAGIC {
        return Err("invalid DMMETA magic (not a Demantoid dynamic library)".to_string());
    }
    let mut cur = Cursor::new(&bytes[8..]);
    let abi_version = cur.read_u32().map_err(str::to_string)?;
    if abi_version != DM_ABI_VERSION {
        return Err(format!(
            "incompatible Demantoid ABI version {abi_version} (expected {DM_ABI_VERSION})"
        ));
    }
    let flags = cur.read_u32().map_err(str::to_string)?;
    let capabilities = cur.read_u64().map_err(str::to_string)?;
    let abi_hash = cur.read_str().map_err(str::to_string)?;
    let specs_hash = cur.read_str().map_err(str::to_string)?;
    cur.skip_str().map_err(str::to_string)?; // compiler_version
    let target_triple = cur.read_str().map_err(str::to_string)?;
    let module_name = cur.read_str().map_err(str::to_string)?;

    // Skip types table (bounds-checked)
    let ty_count = cur.read_u32().map_err(str::to_string)? as usize;
    for _ in 0..ty_count {
        cur.skip_str().map_err(str::to_string)?; // name
        let _ = cur.read_u32().map_err(str::to_string)?; // flags
        let _ = cur.read_u32().map_err(str::to_string)?; // size
        let _ = cur.read_u32().map_err(str::to_string)?; // align
        cur.skip_str().map_err(str::to_string)?; // drop_sym
        let fcount = cur.read_u32().map_err(str::to_string)? as usize;
        for _ in 0..fcount {
            cur.skip_str().map_err(str::to_string)?; // fname
            cur.skip_str().map_err(str::to_string)?; // fty
            let _ = cur.read_u32().map_err(str::to_string)?; // offset
        }
        let icount = cur.read_u32().map_err(str::to_string)? as usize;
        for _ in 0..icount {
            cur.skip_str().map_err(str::to_string)?; // invariant
        }
    }

    // Read symbols table
    let sym_count = cur.read_u32().map_err(str::to_string)? as usize;
    let mut symbols = Vec::with_capacity(sym_count.min(4096));
    for _ in 0..sym_count {
        let exported_sym = cur.read_str().map_err(str::to_string)?;
        let qualified_name = cur.read_str().map_err(str::to_string)?;
        let fn_flags = cur.read_u32().map_err(str::to_string)?;
        let pcount = cur.read_u32().map_err(str::to_string)? as usize;
        let mut params = Vec::with_capacity(pcount.min(64));
        for _ in 0..pcount {
            cur.skip_str().map_err(str::to_string)?; // pname
            cur.skip_str().map_err(str::to_string)?; // pty
            let mode = cur.read_u8().map_err(str::to_string)?;
            let is_linear = cur.read_u8().map_err(str::to_string)? != 0;
            let _is_view = cur.read_u8().map_err(str::to_string)? != 0;
            params.push(RtDmParam { mode, is_linear });
        }
        cur.skip_str().map_err(str::to_string)?; // ret_type
        let ret_is_linear = cur.read_u8().map_err(str::to_string)? != 0;
        let req_count = cur.read_u32().map_err(str::to_string)? as usize;
        for _ in 0..req_count {
            cur.skip_str().map_err(str::to_string)?;
        }
        let ens_count = cur.read_u32().map_err(str::to_string)? as usize;
        for _ in 0..ens_count {
            cur.skip_str().map_err(str::to_string)?;
        }
        symbols.push(RtDmSymbol {
            exported_sym,
            qualified_name,
            fn_flags,
            params,
            ret_is_linear,
        });
    }

    Ok(RtDmMeta {
        abi_version,
        flags,
        capabilities,
        abi_hash,
        specs_hash,
        target_triple,
        module_name,
        symbols,
    })
}

unsafe fn os_open(path: *const c_char) -> Result<*mut c_void, String> {
    #[cfg(unix)]
    {
        let h = dlopen(path, RTLD_NOW);
        if h.is_null() {
            let err_p = dlerror();
            let msg = if err_p.is_null() {
                "dlopen failed".to_string()
            } else {
                CStr::from_ptr(err_p).to_string_lossy().into_owned()
            };
            Err(msg)
        } else {
            Ok(h)
        }
    }
    #[cfg(windows)]
    {
        let h = LoadLibraryA(path);
        if h.is_null() {
            Err("LoadLibraryA failed".to_string())
        } else {
            Ok(h)
        }
    }
}

unsafe fn os_sym(handle: *mut c_void, sym: *const c_char) -> *mut c_void {
    #[cfg(unix)]
    {
        dlsym(handle, sym)
    }
    #[cfg(windows)]
    {
        GetProcAddress(handle, sym)
    }
}

unsafe fn os_close(handle: *mut c_void) {
    if handle.is_null() {
        return;
    }
    #[cfg(unix)]
    {
        let _ = dlclose(handle);
    }
    #[cfg(windows)]
    {
        let _ = FreeLibrary(handle);
    }
}

unsafe fn write_str_out(s: &str, out_len: *mut usize) -> *const c_void {
    if !out_len.is_null() {
        *out_len = s.len();
    }
    s.as_ptr() as *const c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_open(path: *const c_char) -> *mut c_void {
    if path.is_null() {
        set_last_error("null path passed to DynLib.open");
        return ptr::null_mut();
    }
    let os_handle = match os_open(path) {
        Ok(h) => h,
        Err(e) => {
            set_last_error(e);
            return ptr::null_mut();
        }
    };

    let desc_sym = os_sym(os_handle, c"__dm_abi_descriptor".as_ptr());
    if desc_sym.is_null() {
        os_close(os_handle);
        set_last_error("missing `__dm_abi_descriptor`: not a Demantoid dynamic library");
        return ptr::null_mut();
    }

    type DescFn = unsafe extern "C" fn(*mut u64) -> *const u8;
    let desc_fn: DescFn = core::mem::transmute(desc_sym);
    let mut blob_len: u64 = 0;
    let blob_ptr = desc_fn(&mut blob_len);
    if blob_ptr.is_null() || blob_len < DM_META_MAGIC.len() as u64 {
        os_close(os_handle);
        set_last_error("`__dm_abi_descriptor` returned null or empty DMMETA payload");
        return ptr::null_mut();
    }

    let bytes = core::slice::from_raw_parts(blob_ptr, blob_len as usize);
    let meta = match decode_dm_meta(bytes) {
        Ok(m) => m,
        Err(e) => {
            os_close(os_handle);
            set_last_error(e);
            return ptr::null_mut();
        }
    };

    set_last_error("");
    Box::into_raw(Box::new(LoadedDynLib { os_handle, meta })) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_close(handle: *mut c_void) {
    if handle.is_null() {
        return;
    }
    let boxed = Box::from_raw(handle as *mut LoadedDynLib);
    os_close(boxed.os_handle);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_last_error(out_len: *mut usize) -> *const c_void {
    LAST_ERR.with(|cell| {
        let s = cell.borrow();
        write_str_out(&s, out_len)
    })
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_verify_policy(
    handle: *const c_void,
    require_no_alloc: u8,
    require_verified_all: u8,
    allowed_caps: u64,
    expected_specs_hash: *const c_char,
    expected_abi_hash: *const c_char,
) -> i32 {
    if handle.is_null() {
        set_last_error("null DynLib handle");
        return -99;
    }
    let lib = &*(handle as *const LoadedDynLib);
    if require_no_alloc != 0 && (lib.meta.flags & DM_FLAG_NO_ALLOC) == 0 {
        set_last_error("policy violation: library is not `no_alloc`");
        return -1;
    }
    if require_verified_all != 0 && (lib.meta.flags & DM_FLAG_VERIFIED_ALL) == 0 {
        set_last_error("policy violation: library was not built with `--verified`");
        return -2;
    }
    let disallowed = lib.meta.capabilities & !allowed_caps;
    if disallowed != 0 {
        set_last_error(format!(
            "policy violation: disallowed capabilities bitmask 0x{disallowed:x}"
        ));
        return -3;
    }
    if !expected_specs_hash.is_null() {
        let exp = CStr::from_ptr(expected_specs_hash).to_string_lossy();
        if !exp.is_empty() && exp.as_ref() != lib.meta.specs_hash {
            set_last_error(format!(
                "policy violation: specs_hash mismatch (expected={}, actual={})",
                exp, lib.meta.specs_hash
            ));
            return -4;
        }
    }
    if !expected_abi_hash.is_null() {
        let exp = CStr::from_ptr(expected_abi_hash).to_string_lossy();
        if !exp.is_empty() && exp.as_ref() != lib.meta.abi_hash {
            set_last_error(format!(
                "policy violation: abi_hash mismatch (expected={}, actual={})",
                exp, lib.meta.abi_hash
            ));
            return -5;
        }
    }
    set_last_error("");
    0
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_abi_version(handle: *const c_void) -> u32 {
    if handle.is_null() {
        return 0;
    }
    (*(handle as *const LoadedDynLib)).meta.abi_version
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_flags(handle: *const c_void) -> u32 {
    if handle.is_null() {
        return 0;
    }
    (*(handle as *const LoadedDynLib)).meta.flags
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_capabilities(handle: *const c_void) -> u64 {
    if handle.is_null() {
        return 0;
    }
    (*(handle as *const LoadedDynLib)).meta.capabilities
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_module_name(
    handle: *const c_void,
    out_len: *mut usize,
) -> *const c_void {
    if handle.is_null() {
        return write_str_out("", out_len);
    }
    let lib = &*(handle as *const LoadedDynLib);
    write_str_out(&lib.meta.module_name, out_len)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_abi_hash(
    handle: *const c_void,
    out_len: *mut usize,
) -> *const c_void {
    if handle.is_null() {
        return write_str_out("", out_len);
    }
    let lib = &*(handle as *const LoadedDynLib);
    write_str_out(&lib.meta.abi_hash, out_len)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_specs_hash(
    handle: *const c_void,
    out_len: *mut usize,
) -> *const c_void {
    if handle.is_null() {
        return write_str_out("", out_len);
    }
    let lib = &*(handle as *const LoadedDynLib);
    write_str_out(&lib.meta.specs_hash, out_len)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_target_triple(
    handle: *const c_void,
    out_len: *mut usize,
) -> *const c_void {
    if handle.is_null() {
        return write_str_out("", out_len);
    }
    let lib = &*(handle as *const LoadedDynLib);
    write_str_out(&lib.meta.target_triple, out_len)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_symbol_count(handle: *const c_void) -> usize {
    if handle.is_null() {
        return 0;
    }
    (*(handle as *const LoadedDynLib)).meta.symbols.len()
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_find_symbol(
    handle: *const c_void,
    name: *const c_char,
) -> i64 {
    if handle.is_null() || name.is_null() {
        return -1;
    }
    let lib = &*(handle as *const LoadedDynLib);
    let needle = CStr::from_ptr(name).to_string_lossy();
    for (idx, sym) in lib.meta.symbols.iter().enumerate() {
        if sym.qualified_name == needle.as_ref() || sym.exported_sym == needle.as_ref() {
            return idx as i64;
        }
    }
    -1
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_symbol_name(
    handle: *const c_void,
    idx: usize,
    out_len: *mut usize,
) -> *const c_void {
    if handle.is_null() {
        return write_str_out("", out_len);
    }
    let lib = &*(handle as *const LoadedDynLib);
    match lib.meta.symbols.get(idx) {
        Some(sym) => write_str_out(&sym.qualified_name, out_len),
        None => write_str_out("", out_len),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_symbol_flags(handle: *const c_void, idx: usize) -> u32 {
    if handle.is_null() {
        return 0;
    }
    let lib = &*(handle as *const LoadedDynLib);
    lib.meta.symbols.get(idx).map(|s| s.fn_flags).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_symbol_param_count(
    handle: *const c_void,
    idx: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let lib = &*(handle as *const LoadedDynLib);
    lib.meta
        .symbols
        .get(idx)
        .map(|s| s.params.len())
        .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_symbol_param_mode(
    handle: *const c_void,
    idx: usize,
    param_idx: usize,
) -> u8 {
    if handle.is_null() {
        return 255;
    }
    let lib = &*(handle as *const LoadedDynLib);
    lib.meta
        .symbols
        .get(idx)
        .and_then(|s| s.params.get(param_idx))
        .map(|p| p.mode)
        .unwrap_or(255)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_symbol_param_is_linear(
    handle: *const c_void,
    idx: usize,
    param_idx: usize,
) -> u8 {
    if handle.is_null() {
        return 0;
    }
    let lib = &*(handle as *const LoadedDynLib);
    lib.meta
        .symbols
        .get(idx)
        .and_then(|s| s.params.get(param_idx))
        .map(|p| u8::from(p.is_linear))
        .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_symbol_ret_is_linear(
    handle: *const c_void,
    idx: usize,
) -> u8 {
    if handle.is_null() {
        return 0;
    }
    let lib = &*(handle as *const LoadedDynLib);
    lib.meta
        .symbols
        .get(idx)
        .map(|s| u8::from(s.ret_is_linear))
        .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_dynlib_resolve_ptr(
    handle: *const c_void,
    idx: usize,
) -> *mut c_void {
    if handle.is_null() {
        set_last_error("null DynLib handle");
        return ptr::null_mut();
    }
    let lib = &*(handle as *const LoadedDynLib);
    let Some(sym) = lib.meta.symbols.get(idx) else {
        set_last_error("symbol index out of bounds");
        return ptr::null_mut();
    };
    let Ok(csym) = CString::new(sym.exported_sym.as_str()) else {
        set_last_error("invalid NUL byte in symbol name");
        return ptr::null_mut();
    };
    let p = os_sym(lib.os_handle, csym.as_ptr());
    if p.is_null() {
        set_last_error(format!(
            "exported symbol `{}` not found in shared library",
            sym.exported_sym
        ));
    }
    p
}
