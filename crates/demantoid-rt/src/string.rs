//! `DmString` (24B on 64-bit / 12B on 32-bit COW + inline SSO + Static + Arc Heap + Region)
//! and `DmStr` (`StrView`, borrowed 2-word slice).

use core::ffi::{c_char, c_int};
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{fence, AtomicUsize, Ordering};

use crate::alloc::{dme_alloc, dme_free, dme_realloc, AllocHint};
use crate::math::format_f64_g6;
use crate::mem::{dm_checked_add_size, dm_grow_cap, dm_oom_abort, dm_str_oob_abort};

pub const DM_STR_SIZE: usize = size_of::<*const u8>() * 3;
pub const DM_SSO_MAX: usize = DM_STR_SIZE - 1;
pub const DM_TAG_STATIC: u8 = 0x80;
pub const DM_TAG_HEAP: u8 = 0x81;
pub const DM_TAG_REGION: u8 = 0x82;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DmString {
    pub _align: [usize; 0],
    pub raw: [u8; DM_STR_SIZE],
}

impl DmString {
    #[inline]
    pub const fn empty() -> Self {
        let mut raw = [0u8; DM_STR_SIZE];
        raw[DM_SSO_MAX] = DM_SSO_MAX as u8;
        Self { _align: [], raw }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DmStr {
    pub ptr: *const u8,
    pub len: usize,
}

impl DmStr {
    #[inline]
    pub const fn empty() -> Self {
        Self {
            ptr: c"".as_ptr() as *const u8,
            len: 0,
        }
    }

    #[inline]
    pub unsafe fn as_slice<'a>(&self) -> &'a [u8] {
        if self.len == 0 || self.ptr.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(self.ptr, self.len)
        }
    }
}

#[repr(C)]
pub(crate) struct DmHeapStrHeader {
    pub rc: AtomicUsize,
    pub cap: usize,
}

#[inline]
pub(crate) fn dm_is_ascii_space(c: u8) -> bool {
    c == b' ' || c.wrapping_sub(b'\t') <= 4
}

#[inline]
pub(crate) fn dm_encode_utf8_char(ch: i32, out: &mut [u8; 4]) -> usize {
    let cp = ch as u32;
    if ch < 0 || cp > 0x10_FFFF || (0xD800..=0xDFFF).contains(&cp) {
        return 0;
    }
    if cp <= 0x7F {
        out[0] = cp as u8;
        1
    } else if cp <= 0x7FF {
        out[0] = (0xC0 | (cp >> 6)) as u8;
        out[1] = (0x80 | (cp & 0x3F)) as u8;
        2
    } else if cp <= 0xFFFF {
        out[0] = (0xE0 | (cp >> 12)) as u8;
        out[1] = (0x80 | ((cp >> 6) & 0x3F)) as u8;
        out[2] = (0x80 | (cp & 0x3F)) as u8;
        3
    } else {
        out[0] = (0xF0 | (cp >> 18)) as u8;
        out[1] = (0x80 | ((cp >> 12) & 0x3F)) as u8;
        out[2] = (0x80 | ((cp >> 6) & 0x3F)) as u8;
        out[3] = (0x80 | (cp & 0x3F)) as u8;
        4
    }
}

#[inline]
pub(crate) fn dm_str_write_ptr_len(s: &mut DmString, ptr_val: *const u8, len: usize, tag: u8) {
    s.raw = [0u8; DM_STR_SIZE];
    let p_bytes = (ptr_val as usize).to_ne_bytes();
    let l_bytes = len.to_ne_bytes();
    let w = size_of::<usize>();
    s.raw[..w].copy_from_slice(&p_bytes);
    s.raw[w..2 * w].copy_from_slice(&l_bytes);
    s.raw[DM_SSO_MAX] = tag;
}

/// Fast in-place length update for an already-initialized `DM_TAG_HEAP` `DmString`
/// whose `ptr` and `tag` have not changed (avoids zeroing all 24 bytes).
#[inline]
pub(crate) fn dm_str_set_heap_len(s: &mut DmString, len: usize) {
    let w = size_of::<usize>();
    s.raw[w..2 * w].copy_from_slice(&len.to_ne_bytes());
}

#[inline]
pub(crate) fn dm_str_read_ptr_len(s: &DmString) -> (*const u8, usize) {
    let w = size_of::<usize>();
    let mut p_bytes = [0u8; size_of::<usize>()];
    let mut l_bytes = [0u8; size_of::<usize>()];
    p_bytes.copy_from_slice(&s.raw[..w]);
    l_bytes.copy_from_slice(&s.raw[w..2 * w]);
    (
        usize::from_ne_bytes(p_bytes) as *const u8,
        usize::from_ne_bytes(l_bytes),
    )
}

pub(crate) fn dm_string_from_rust_str(s: &str) -> DmString {
    unsafe { dm_string_from_bytes(s.as_ptr() as *const c_char, s.len()) }
}

pub(crate) fn dm_string_from_rust_bytes(b: &[u8]) -> DmString {
    unsafe { dm_string_from_bytes(b.as_ptr() as *const c_char, b.len()) }
}

pub(crate) unsafe fn dm_str_to_rust_string(s: *const DmStr) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let slice = (*s).as_slice();
    Some(String::from_utf8_lossy(slice).into_owned())
}

#[inline]
fn dm_find_sub(hay: &[u8], needle: &[u8]) -> i64 {
    if needle.is_empty() {
        return 0;
    }
    if needle.len() > hay.len() {
        return -1;
    }
    let first = needle[0];
    if needle.len() == 1 {
        return match hay.iter().position(|&b| b == first) {
            Some(i) => i as i64,
            None => -1,
        };
    }
    let limit = hay.len() - needle.len() + 1;
    let mut i = 0;
    while i < limit {
        if let Some(rel) = hay[i..limit].iter().position(|&b| b == first) {
            let pos = i + rel;
            if hay[pos + 1..pos + needle.len()] == needle[1..] {
                return pos as i64;
            }
            i = pos + 1;
        } else {
            return -1;
        }
    }
    -1
}

#[inline]
fn dm_rfind_sub(hay: &[u8], needle: &[u8]) -> i64 {
    if needle.is_empty() {
        return hay.len() as i64;
    }
    if needle.len() > hay.len() {
        return -1;
    }
    let first = needle[0];
    if needle.len() == 1 {
        return match hay.iter().rposition(|&b| b == first) {
            Some(i) => i as i64,
            None => -1,
        };
    }
    let mut search_end = hay.len() - needle.len() + 1;
    while search_end > 0 {
        if let Some(pos) = hay[..search_end].iter().rposition(|&b| b == first) {
            if hay[pos + 1..pos + needle.len()] == needle[1..] {
                return pos as i64;
            }
            search_end = pos;
        } else {
            return -1;
        }
    }
    -1
}

// ==================== DmString Core ====================

#[no_mangle]
pub extern "C" fn dm_string_from_static(ptr_val: *const c_char, len: usize) -> DmString {
    let mut s = DmString::empty();
    let (p, real_len) = if ptr_val.is_null() {
        (c"".as_ptr() as *const u8, 0)
    } else {
        (ptr_val as *const u8, len)
    };
    dm_str_write_ptr_len(&mut s, p, real_len, DM_TAG_STATIC);
    s
}

#[no_mangle]
pub unsafe extern "C" fn dm_string_from_bytes(ptr_val: *const c_char, len: usize) -> DmString {
    let mut s = DmString {
        _align: [],
        raw: [0u8; DM_STR_SIZE],
    };
    if len <= DM_SSO_MAX {
        if len > 0 && !ptr_val.is_null() {
            ptr::copy_nonoverlapping(ptr_val as *const u8, s.raw.as_mut_ptr(), len);
        }
        s.raw[len] = 0;
        s.raw[DM_SSO_MAX] = (DM_SSO_MAX - len) as u8;
        return s;
    }
    let total = dm_checked_add_size(
        size_of::<DmHeapStrHeader>(),
        dm_checked_add_size(len, 1, "dm_string_from_bytes"),
        "dm_string_from_bytes",
    );
    let hdr = dme_alloc(total, AllocHint::Immutable) as *mut DmHeapStrHeader;
    if hdr.is_null() {
        crate::io::raw_write_stderr_str("demantoid: out of memory allocating String (");
        crate::io::raw_write_u64(2, len as u64);
        crate::io::raw_write_stderr_str(" bytes)\n");
        crate::io::raw_abort();
    }
    ptr::write(
        hdr,
        DmHeapStrHeader {
            rc: AtomicUsize::new(1),
            cap: len,
        },
    );
    let data = hdr.add(1) as *mut u8;
    if !ptr_val.is_null() {
        ptr::copy_nonoverlapping(ptr_val as *const u8, data, len);
    } else {
        ptr::write_bytes(data, 0, len);
    }
    *data.add(len) = 0;
    dm_str_write_ptr_len(&mut s, data, len, DM_TAG_HEAP);
    s
}

#[no_mangle]
pub unsafe extern "C" fn dm_string_as_str(s: *const DmString) -> DmStr {
    let sr = &*s;
    let tag = sr.raw[DM_SSO_MAX];
    if (tag as usize) <= DM_SSO_MAX {
        DmStr {
            ptr: sr.raw.as_ptr(),
            len: DM_SSO_MAX - (tag as usize),
        }
    } else {
        let (ptr_val, len) = dm_str_read_ptr_len(sr);
        DmStr { ptr: ptr_val, len }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_string_as_cstr(s: *const DmString) -> *const c_char {
    dm_string_as_str(s).ptr as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn dm_string_clone(s: *const DmString) -> DmString {
    let sr = &*s;
    if sr.raw[DM_SSO_MAX] == DM_TAG_HEAP {
        let (ptr_val, _len) = dm_str_read_ptr_len(sr);
        let hdr = (ptr_val as *mut DmHeapStrHeader).sub(1);
        let old = (*hdr).rc.fetch_add(1, Ordering::Relaxed);
        if old > (isize::MAX as usize) {
            crate::io::raw_abort();
        }
    }
    *sr
}

#[no_mangle]
pub unsafe extern "C" fn dm_string_drop(s: *mut DmString) {
    let sr = &mut *s;
    if sr.raw[DM_SSO_MAX] == DM_TAG_HEAP {
        let (ptr_val, _len) = dm_str_read_ptr_len(sr);
        let hdr = (ptr_val as *mut DmHeapStrHeader).sub(1);
        if (*hdr).rc.load(Ordering::Acquire) == 1 {
            dme_free(hdr as *mut u8);
        } else if (*hdr).rc.fetch_sub(1, Ordering::Release) == 1 {
            fence(Ordering::Acquire);
            dme_free(hdr as *mut u8);
        }
        sr.raw = [0u8; DM_STR_SIZE];
        sr.raw[DM_SSO_MAX] = DM_SSO_MAX as u8;
    }
}

// ==================== DmStr Operations ====================

#[no_mangle]
pub extern "C" fn dm_str_len(s: DmStr) -> usize {
    s.len
}

#[no_mangle]
pub extern "C" fn dm_str_is_empty(s: DmStr) -> bool {
    s.len == 0
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_eq(a: DmStr, b: DmStr) -> bool {
    if a.len != b.len {
        return false;
    }
    if a.len == 0 || a.ptr == b.ptr {
        return true;
    }
    a.as_slice() == b.as_slice()
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_is_blank(s: DmStr) -> bool {
    s.as_slice().iter().all(|&b| dm_is_ascii_space(b))
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_trim(s: DmStr) -> DmStr {
    let bytes = s.as_slice();
    let mut start = 0usize;
    while start < bytes.len() && dm_is_ascii_space(bytes[start]) {
        start += 1;
    }
    let mut end = bytes.len();
    while end > start && dm_is_ascii_space(bytes[end - 1]) {
        end -= 1;
    }
    DmStr {
        ptr: if s.ptr.is_null() {
            c"".as_ptr() as *const u8
        } else {
            s.ptr.add(start)
        },
        len: end - start,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_starts_with(s: DmStr, prefix: DmStr) -> bool {
    if prefix.len > s.len {
        return false;
    }
    if prefix.len == 0 {
        return true;
    }
    if prefix.ptr.is_null() || s.ptr.is_null() {
        return false;
    }
    s.as_slice().starts_with(prefix.as_slice())
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_ends_with(s: DmStr, suffix: DmStr) -> bool {
    if suffix.len > s.len {
        return false;
    }
    if suffix.len == 0 {
        return true;
    }
    if suffix.ptr.is_null() || s.ptr.is_null() {
        return false;
    }
    s.as_slice().ends_with(suffix.as_slice())
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_contains(haystack: DmStr, needle: DmStr) -> bool {
    dm_find_sub(haystack.as_slice(), needle.as_slice()) >= 0
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_index_of_char(s: DmStr, ch: i32) -> i64 {
    if s.len == 0 {
        return -1;
    }
    if (ch as u32) <= 0x7F {
        return match s.as_slice().iter().position(|&b| b == ch as u8) {
            Some(i) => i as i64,
            None => -1,
        };
    }
    let mut utf8 = [0u8; 4];
    let n = dm_encode_utf8_char(ch, &mut utf8);
    if n == 0 {
        return -1;
    }
    dm_find_sub(s.as_slice(), &utf8[..n])
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_slice(s: DmStr, mut start: usize, mut end: usize) -> DmStr {
    if start > s.len {
        start = s.len;
    }
    if end > s.len {
        end = s.len;
    }
    if end < start {
        end = start;
    }
    DmStr {
        ptr: if s.ptr.is_null() {
            c"".as_ptr() as *const u8
        } else {
            s.ptr.add(start)
        },
        len: end - start,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_take_chars(s: DmStr, max_chars: usize) -> DmStr {
    let bytes = s.as_slice();
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() && count < max_chars {
        let c = bytes[i];
        let step = if (c & 0x80) == 0x00 {
            1
        } else if (c & 0xE0) == 0xC0 {
            2
        } else if (c & 0xF0) == 0xE0 {
            3
        } else if (c & 0xF8) == 0xF0 {
            4
        } else {
            1
        };
        if i + step > bytes.len() {
            break;
        }
        i += step;
        count += 1;
    }
    DmStr {
        ptr: if s.ptr.is_null() {
            c"".as_ptr() as *const u8
        } else {
            s.ptr
        },
        len: i,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_byte_at(s: DmStr, idx: usize) -> u8 {
    if s.ptr.is_null() {
        dm_str_oob_abort(idx, 0);
    }
    if idx >= s.len {
        dm_str_oob_abort(idx, s.len);
    }
    *s.ptr.add(idx)
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_to_string(s: DmStr) -> DmString {
    dm_string_from_bytes(s.ptr as *const c_char, s.len)
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_upcase(s: DmStr) -> DmString {
    let mut out = dm_string_from_bytes(s.ptr as *const c_char, s.len);
    let tag = out.raw[DM_SSO_MAX];
    if (tag as usize) <= DM_SSO_MAX {
        let len = DM_SSO_MAX - (tag as usize);
        for b in &mut out.raw[..len] {
            if b.is_ascii_lowercase() {
                *b -= 32;
            }
        }
    } else if tag == DM_TAG_HEAP {
        let (ptr_val, len) = dm_str_read_ptr_len(&out);
        let mut_ptr = ptr_val as *mut u8;
        for i in 0..len {
            let c = *mut_ptr.add(i);
            if c.is_ascii_lowercase() {
                *mut_ptr.add(i) = c - 32;
            }
        }
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_downcase(s: DmStr) -> DmString {
    let mut out = dm_string_from_bytes(s.ptr as *const c_char, s.len);
    let tag = out.raw[DM_SSO_MAX];
    if (tag as usize) <= DM_SSO_MAX {
        let len = DM_SSO_MAX - (tag as usize);
        for b in &mut out.raw[..len] {
            if b.is_ascii_uppercase() {
                *b += 32;
            }
        }
    } else if tag == DM_TAG_HEAP {
        let (ptr_val, len) = dm_str_read_ptr_len(&out);
        let mut_ptr = ptr_val as *mut u8;
        for i in 0..len {
            let c = *mut_ptr.add(i);
            if c.is_ascii_uppercase() {
                *mut_ptr.add(i) = c + 32;
            }
        }
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_parse_i64(s: DmStr) -> i64 {
    let t = dm_str_trim(s);
    let bytes = t.as_slice();
    if bytes.is_empty() {
        return 0;
    }
    let mut neg = false;
    let mut i = 0usize;
    if bytes[0] == b'-' {
        neg = true;
        i = 1;
    } else if bytes[0] == b'+' {
        i = 1;
    }
    let mut acc: u64 = 0;
    while i < bytes.len() {
        let c = bytes[i];
        i += 1;
        if c == b'_' {
            continue;
        }
        if !c.is_ascii_digit() {
            break;
        }
        acc = acc.wrapping_mul(10).wrapping_add((c - b'0') as u64);
    }
    if neg {
        0u64.wrapping_sub(acc) as i64
    } else {
        acc as i64
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_str_concat(a: DmStr, b: DmStr) -> DmString {
    let total = dm_checked_add_size(a.len, b.len, "dm_str_concat");
    if total <= DM_SSO_MAX {
        let mut s = DmString {
            _align: [],
            raw: [0u8; DM_STR_SIZE],
        };
        if a.len > 0 && !a.ptr.is_null() {
            ptr::copy_nonoverlapping(a.ptr, s.raw.as_mut_ptr(), a.len);
        }
        if b.len > 0 && !b.ptr.is_null() {
            ptr::copy_nonoverlapping(b.ptr, s.raw.as_mut_ptr().add(a.len), b.len);
        }
        s.raw[total] = 0;
        s.raw[DM_SSO_MAX] = (DM_SSO_MAX - total) as u8;
        return s;
    }
    let alloc_bytes = dm_checked_add_size(
        size_of::<DmHeapStrHeader>(),
        dm_checked_add_size(total, 1, "dm_str_concat"),
        "dm_str_concat",
    );
    let hdr = dme_alloc(alloc_bytes, AllocHint::Immutable) as *mut DmHeapStrHeader;
    if hdr.is_null() {
        dm_oom_abort("dm_str_concat");
    }
    ptr::write(
        hdr,
        DmHeapStrHeader {
            rc: AtomicUsize::new(1),
            cap: total,
        },
    );
    let dst = hdr.add(1) as *mut u8;
    if a.len > 0 {
        if !a.ptr.is_null() {
            ptr::copy_nonoverlapping(a.ptr, dst, a.len);
        } else {
            ptr::write_bytes(dst, 0, a.len);
        }
    }
    if b.len > 0 {
        if !b.ptr.is_null() {
            ptr::copy_nonoverlapping(b.ptr, dst.add(a.len), b.len);
        } else {
            ptr::write_bytes(dst.add(a.len), 0, b.len);
        }
    }
    *dst.add(total) = 0;
    let mut s = DmString::empty();
    dm_str_write_ptr_len(&mut s, dst, total, DM_TAG_HEAP);
    s
}

// ==================== Integer Decimal Formatting ====================

static DM_DIGITS_100: &[u8; 200] =
    b"00010203040506070809\
      10111213141516171819\
      20212223242526272829\
      30313233343536373839\
      40414243444546474849\
      50515253545556575859\
      60616263646566676869\
      70717273747576777879\
      80818283848586878889\
      90919293949596979899";

#[inline]
fn dm_fmt_u64_into(buf: &mut [u8; 32], mut u: u64) -> usize {
    let mut pos = buf.len();
    while u >= 100 {
        let rem = ((u % 100) * 2) as usize;
        u /= 100;
        pos -= 2;
        buf[pos] = DM_DIGITS_100[rem];
        buf[pos + 1] = DM_DIGITS_100[rem + 1];
    }
    if u >= 10 {
        let rem = (u * 2) as usize;
        pos -= 2;
        buf[pos] = DM_DIGITS_100[rem];
        buf[pos + 1] = DM_DIGITS_100[rem + 1];
    } else {
        pos -= 1;
        buf[pos] = b'0' + (u as u8);
    }
    pos
}

fn dm_fmt_u128_into(buf: &mut [u8; 48], mut v: u128) -> usize {
    let mut pos = buf.len();
    if v == 0 {
        pos -= 1;
        buf[pos] = b'0';
        return pos;
    }
    while v > 0 {
        pos -= 1;
        buf[pos] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    pos
}

// ==================== Portable Pointer-ABI Shims ====================

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_from_static(
    out: *mut DmString,
    ptr_val: *const c_char,
    len: usize,
) {
    *out = dm_string_from_static(ptr_val, len);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_from_bytes(
    out: *mut DmString,
    ptr_val: *const c_char,
    len: usize,
) {
    *out = dm_string_from_bytes(ptr_val, len);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_as_str(out: *mut DmStr, s: *const DmString) {
    *out = dm_string_as_str(s);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_clone(out: *mut DmString, s: *const DmString) {
    *out = dm_string_clone(s);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_drop(s: *mut DmString) {
    dm_string_drop(s);
}

// ==================== COW + Inline-SSO Mutable DmString ====================

#[inline]
unsafe fn dm_heap_str_alloc(cap: usize, what: &str) -> *mut u8 {
    let total = dm_checked_add_size(
        size_of::<DmHeapStrHeader>(),
        dm_checked_add_size(cap, 1, what),
        what,
    );
    let hdr = dme_alloc(total, AllocHint::Growable) as *mut DmHeapStrHeader;
    if hdr.is_null() {
        dm_oom_abort(what);
    }
    ptr::write(
        hdr,
        DmHeapStrHeader {
            rc: AtomicUsize::new(1),
            cap,
        },
    );
    hdr.add(1) as *mut u8
}

#[inline]
unsafe fn dm_heap_hdr_release(hdr: *mut DmHeapStrHeader) {
    if (*hdr).rc.fetch_sub(1, Ordering::Release) == 1 {
        fence(Ordering::Acquire);
        dme_free(hdr as *mut u8);
    }
}

unsafe fn dm_string_push_bytes<const MAY_ALIAS: bool>(
    s: *mut DmString,
    add_ptr: *const u8,
    add_len: usize,
) {
    if s.is_null() || add_len == 0 || add_ptr.is_null() {
        return;
    }
    let raw_const = ptr::addr_of!((*s).raw) as *const u8;
    let tag = *raw_const.add(DM_SSO_MAX);

    if (tag as usize) <= DM_SSO_MAX {
        let cur_len = DM_SSO_MAX - (tag as usize);
        let total = dm_checked_add_size(cur_len, add_len, "dm_rt_string_push_str");
        if total <= DM_SSO_MAX {
            let raw_mut = ptr::addr_of_mut!((*s).raw) as *mut u8;
            if MAY_ALIAS {
                ptr::copy(add_ptr, raw_mut.add(cur_len), add_len);
            } else {
                ptr::copy_nonoverlapping(add_ptr, raw_mut.add(cur_len), add_len);
            }
            *raw_mut.add(total) = 0;
            *raw_mut.add(DM_SSO_MAX) = (DM_SSO_MAX - total) as u8;
            return;
        }
        // SSO -> Heap promotion: read both existing bytes and add_ptr before mutating *s.
        let new_cap = dm_grow_cap(0, total, 32, "dm_rt_string_push_str");
        let dst = dm_heap_str_alloc(new_cap, "dm_rt_string_push_str");
        if cur_len > 0 {
            ptr::copy_nonoverlapping(raw_const, dst, cur_len);
        }
        ptr::copy_nonoverlapping(add_ptr, dst.add(cur_len), add_len);
        *dst.add(total) = 0;
        dm_str_write_ptr_len(&mut *s, dst, total, DM_TAG_HEAP);
        return;
    }

    let (ptr_val, cur_len) = dm_str_read_ptr_len(&*s);
    let total = dm_checked_add_size(cur_len, add_len, "dm_rt_string_push_str");

    if tag == DM_TAG_HEAP {
        let hdr = (ptr_val as *mut DmHeapStrHeader).sub(1);
        if (*hdr).rc.load(Ordering::Acquire) == 1 {
            let cur_cap = (*hdr).cap;
            if total <= cur_cap {
                let data = ptr_val as *mut u8;
                if MAY_ALIAS {
                    ptr::copy(add_ptr, data.add(cur_len), add_len);
                } else {
                    ptr::copy_nonoverlapping(add_ptr, data.add(cur_len), add_len);
                }
                *data.add(total) = 0;
                dm_str_set_heap_len(&mut *s, total);
                return;
            }
            // Guard against self-aliasing (e.g. s.push!(s) or s.push!(s.slice(...))) across realloc.
            let self_offset = if MAY_ALIAS {
                let start = ptr_val as usize;
                let end = start.saturating_add(cur_cap);
                let sp = add_ptr as usize;
                if sp >= start && sp < end {
                    Some(sp - start)
                } else {
                    None
                }
            } else {
                None
            };

            let new_cap = dm_grow_cap(cur_cap, total, 32, "dm_rt_string_push_str");
            let alloc_bytes = dm_checked_add_size(
                size_of::<DmHeapStrHeader>(),
                dm_checked_add_size(new_cap, 1, "dm_rt_string_push_str"),
                "dm_rt_string_push_str",
            );
            let new_hdr =
                dme_realloc(hdr as *mut u8, alloc_bytes, AllocHint::Growable) as *mut DmHeapStrHeader;
            if new_hdr.is_null() {
                dm_oom_abort("dm_rt_string_push_str");
            }
            (*new_hdr).cap = new_cap;
            let new_data = new_hdr.add(1) as *mut u8;
            let real_src = match self_offset {
                Some(off) => new_data.add(off) as *const u8,
                None => add_ptr,
            };
            if self_offset.is_some() {
                ptr::copy(real_src, new_data.add(cur_len), add_len);
            } else {
                ptr::copy_nonoverlapping(real_src, new_data.add(cur_len), add_len);
            }
            *new_data.add(total) = 0;
            dm_str_write_ptr_len(&mut *s, new_data, total, DM_TAG_HEAP);
            return;
        }

        // Shared Heap (rc > 1): COW detach into fresh unique Heap buffer before releasing old ref.
        let new_cap = dm_grow_cap(0, total, 32, "dm_rt_string_push_str");
        let dst = dm_heap_str_alloc(new_cap, "dm_rt_string_push_str");
        if cur_len > 0 {
            ptr::copy_nonoverlapping(ptr_val, dst, cur_len);
        }
        ptr::copy_nonoverlapping(add_ptr, dst.add(cur_len), add_len);
        *dst.add(total) = 0;
        dm_heap_hdr_release(hdr);
        dm_str_write_ptr_len(&mut *s, dst, total, DM_TAG_HEAP);
        return;
    }

    // DM_TAG_STATIC or DM_TAG_REGION: NEVER touch ptr - 16, NEVER mutate or free old backing!
    if total <= DM_SSO_MAX {
        let mut out = DmString {
            _align: [],
            raw: [0u8; DM_STR_SIZE],
        };
        if cur_len > 0 && !ptr_val.is_null() {
            ptr::copy_nonoverlapping(ptr_val, out.raw.as_mut_ptr(), cur_len);
        }
        ptr::copy_nonoverlapping(add_ptr, out.raw.as_mut_ptr().add(cur_len), add_len);
        out.raw[total] = 0;
        out.raw[DM_SSO_MAX] = (DM_SSO_MAX - total) as u8;
        *s = out;
        return;
    }

    let new_cap = dm_grow_cap(0, total, 32, "dm_rt_string_push_str");
    let dst = dm_heap_str_alloc(new_cap, "dm_rt_string_push_str");
    if cur_len > 0 {
        if !ptr_val.is_null() {
            ptr::copy_nonoverlapping(ptr_val, dst, cur_len);
        } else {
            ptr::write_bytes(dst, 0, cur_len);
        }
    }
    ptr::copy_nonoverlapping(add_ptr, dst.add(cur_len), add_len);
    *dst.add(total) = 0;
    dm_str_write_ptr_len(&mut *s, dst, total, DM_TAG_HEAP);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_new(out: *mut DmString) {
    if out.is_null() {
        return;
    }
    *out = DmString::empty();
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_with_capacity(out: *mut DmString, cap: i64) {
    if out.is_null() {
        return;
    }
    if cap <= DM_SSO_MAX as i64 {
        *out = DmString::empty();
        return;
    }
    let req_cap =
        usize::try_from(cap).unwrap_or_else(|_| dm_oom_abort("dm_rt_string_with_capacity"));
    let real_cap = if req_cap < 32 { 32 } else { req_cap };
    let data = dm_heap_str_alloc(real_cap, "dm_rt_string_with_capacity");
    *data = 0;
    let mut s = DmString::empty();
    dm_str_write_ptr_len(&mut s, data, 0, DM_TAG_HEAP);
    *out = s;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_str(s: *mut DmString, src: *const DmStr) {
    if s.is_null() || src.is_null() {
        return;
    }
    let add_ptr = (*src).ptr;
    let add_len = (*src).len;
    if add_len == 0 || add_ptr.is_null() {
        return;
    }
    dm_string_push_bytes::<true>(s, add_ptr, add_len);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_bytes(
    s: *mut DmString,
    add_ptr: *const u8,
    add_len: usize,
) {
    dm_string_push_bytes::<false>(s, add_ptr, add_len);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_byte(s: *mut DmString, byte: u8) {
    if s.is_null() {
        return;
    }
    let sr = &mut *s;
    let tag = sr.raw[DM_SSO_MAX];
    if (tag as usize) <= DM_SSO_MAX {
        let len = DM_SSO_MAX - (tag as usize);
        if len < DM_SSO_MAX {
            sr.raw[len] = byte;
            let new_len = len + 1;
            sr.raw[new_len] = 0;
            sr.raw[DM_SSO_MAX] = (DM_SSO_MAX - new_len) as u8;
            return;
        }
    } else if tag == DM_TAG_HEAP {
        let (ptr_val, len) = dm_str_read_ptr_len(sr);
        let hdr = (ptr_val as *mut DmHeapStrHeader).sub(1);
        if (*hdr).rc.load(Ordering::Acquire) == 1 && len < (*hdr).cap {
            let data = ptr_val as *mut u8;
            *data.add(len) = byte;
            let new_len = len + 1;
            *data.add(new_len) = 0;
            dm_str_set_heap_len(sr, new_len);
            return;
        }
    }
    dm_string_push_bytes::<false>(s, &byte as *const u8, 1);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_char(s: *mut DmString, ch: i32) {
    if s.is_null() {
        return;
    }
    if (ch as u32) <= 0x7F {
        dm_rt_string_push_byte(s, ch as u8);
        return;
    }
    let mut utf8 = [0u8; 4];
    let mut n = dm_encode_utf8_char(ch, &mut utf8);
    if n == 0 {
        utf8[0] = 0xEF;
        utf8[1] = 0xBF;
        utf8[2] = 0xBD;
        n = 3;
    }
    dm_string_push_bytes::<false>(s, utf8.as_ptr(), n);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_i64(s: *mut DmString, val: i64) {
    if s.is_null() {
        return;
    }
    let mut tmp = [0u8; 32];
    let neg = val < 0;
    let u = if neg {
        (-(val + 1) as u64) + 1
    } else {
        val as u64
    };
    let mut start = dm_fmt_u64_into(&mut tmp, u);
    if neg {
        start -= 1;
        tmp[start] = b'-';
    }
    let slice = &tmp[start..];
    dm_string_push_bytes::<false>(s, slice.as_ptr(), slice.len());
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_u64(s: *mut DmString, val: u64) {
    if s.is_null() {
        return;
    }
    let mut tmp = [0u8; 32];
    let start = dm_fmt_u64_into(&mut tmp, val);
    let slice = &tmp[start..];
    dm_string_push_bytes::<false>(s, slice.as_ptr(), slice.len());
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_i128(s: *mut DmString, lo: u64, hi: i64) {
    if s.is_null() {
        return;
    }
    let val = ((lo as u128) | ((hi as u64 as u128) << 64)) as i128;
    let mut tmp = [0u8; 48];
    let neg = val < 0;
    let u = val.unsigned_abs();
    let mut start = dm_fmt_u128_into(&mut tmp, u);
    if neg {
        start -= 1;
        tmp[start] = b'-';
    }
    let slice = &tmp[start..];
    dm_string_push_bytes::<false>(s, slice.as_ptr(), slice.len());
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_u128(s: *mut DmString, lo: u64, hi: u64) {
    if s.is_null() {
        return;
    }
    let val = (lo as u128) | ((hi as u128) << 64);
    let mut tmp = [0u8; 48];
    let start = dm_fmt_u128_into(&mut tmp, val);
    let slice = &tmp[start..];
    dm_string_push_bytes::<false>(s, slice.as_ptr(), slice.len());
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_f64(s: *mut DmString, val: f64) {
    if s.is_null() {
        return;
    }
    let formatted = format_f64_g6(val);
    dm_string_push_bytes::<false>(s, formatted.as_ptr(), formatted.len());
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_bool(s: *mut DmString, val: c_int) {
    if s.is_null() {
        return;
    }
    let bytes: &[u8] = if val != 0 { b"true" } else { b"false" };
    dm_string_push_bytes::<false>(s, bytes.as_ptr(), bytes.len());
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_clear(s: *mut DmString) {
    if s.is_null() {
        return;
    }
    let sr = &mut *s;
    if sr.raw[DM_SSO_MAX] == DM_TAG_HEAP {
        let (ptr_val, _len) = dm_str_read_ptr_len(sr);
        let hdr = (ptr_val as *mut DmHeapStrHeader).sub(1);
        if (*hdr).rc.load(Ordering::Acquire) == 1 {
            *(ptr_val as *mut u8) = 0;
            dm_str_set_heap_len(sr, 0);
            return;
        }
        dm_heap_hdr_release(hdr);
    }
    *sr = DmString::empty();
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_reserve(s: *mut DmString, extra: i64) {
    if s.is_null() || extra <= 0 {
        return;
    }
    let extra_u = usize::try_from(extra).unwrap_or_else(|_| dm_oom_abort("dm_rt_string_reserve"));
    let sr = &mut *s;
    let tag = sr.raw[DM_SSO_MAX];

    if (tag as usize) <= DM_SSO_MAX {
        let len = DM_SSO_MAX - (tag as usize);
        let needed = dm_checked_add_size(len, extra_u, "dm_rt_string_reserve");
        if needed <= DM_SSO_MAX {
            return;
        }
        let new_cap = dm_grow_cap(0, needed, 32, "dm_rt_string_reserve");
        let dst = dm_heap_str_alloc(new_cap, "dm_rt_string_reserve");
        if len > 0 {
            ptr::copy_nonoverlapping(sr.raw.as_ptr(), dst, len);
        }
        *dst.add(len) = 0;
        dm_str_write_ptr_len(sr, dst, len, DM_TAG_HEAP);
        return;
    }

    let (ptr_val, len) = dm_str_read_ptr_len(sr);
    let needed = dm_checked_add_size(len, extra_u, "dm_rt_string_reserve");

    if tag == DM_TAG_HEAP {
        let hdr = (ptr_val as *mut DmHeapStrHeader).sub(1);
        if (*hdr).rc.load(Ordering::Acquire) == 1 {
            let cur_cap = (*hdr).cap;
            if needed <= cur_cap {
                return;
            }
            let new_cap = dm_grow_cap(cur_cap, needed, 32, "dm_rt_string_reserve");
            let alloc_bytes = dm_checked_add_size(
                size_of::<DmHeapStrHeader>(),
                dm_checked_add_size(new_cap, 1, "dm_rt_string_reserve"),
                "dm_rt_string_reserve",
            );
            let new_hdr =
                dme_realloc(hdr as *mut u8, alloc_bytes, AllocHint::Growable) as *mut DmHeapStrHeader;
            if new_hdr.is_null() {
                dm_oom_abort("dm_rt_string_reserve");
            }
            (*new_hdr).cap = new_cap;
            let new_data = new_hdr.add(1) as *mut u8;
            *new_data.add(len) = 0;
            dm_str_write_ptr_len(sr, new_data, len, DM_TAG_HEAP);
            return;
        }
        // Shared Heap: allocate unique Heap with cap >= needed, then release old ref.
        let new_cap = dm_grow_cap(0, needed, 32, "dm_rt_string_reserve");
        let dst = dm_heap_str_alloc(new_cap, "dm_rt_string_reserve");
        if len > 0 {
            ptr::copy_nonoverlapping(ptr_val, dst, len);
        }
        *dst.add(len) = 0;
        dm_heap_hdr_release(hdr);
        dm_str_write_ptr_len(sr, dst, len, DM_TAG_HEAP);
        return;
    }

    // DM_TAG_STATIC or DM_TAG_REGION: copy into unique Heap without touching ptr - 16.
    let new_cap = dm_grow_cap(0, needed, 32, "dm_rt_string_reserve");
    let dst = dm_heap_str_alloc(new_cap, "dm_rt_string_reserve");
    if len > 0 {
        if !ptr_val.is_null() {
            ptr::copy_nonoverlapping(ptr_val, dst, len);
        } else {
            ptr::write_bytes(dst, 0, len);
        }
    }
    *dst.add(len) = 0;
    dm_str_write_ptr_len(sr, dst, len, DM_TAG_HEAP);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_truncate(s: *mut DmString, new_len: i64) {
    if s.is_null() {
        return;
    }
    let sr = &mut *s;
    let tag = sr.raw[DM_SSO_MAX];
    let cur_len = if (tag as usize) <= DM_SSO_MAX {
        DM_SSO_MAX - (tag as usize)
    } else {
        dm_str_read_ptr_len(sr).1
    };
    let target = if new_len <= 0 {
        0usize
    } else {
        usize::try_from(new_len).unwrap_or(usize::MAX).min(cur_len)
    };
    if target >= cur_len {
        return;
    }

    if (tag as usize) <= DM_SSO_MAX {
        sr.raw[target] = 0;
        sr.raw[DM_SSO_MAX] = (DM_SSO_MAX - target) as u8;
        return;
    }

    let (ptr_val, _len) = dm_str_read_ptr_len(sr);
    if tag == DM_TAG_HEAP {
        let hdr = (ptr_val as *mut DmHeapStrHeader).sub(1);
        if (*hdr).rc.load(Ordering::Acquire) == 1 {
            *(ptr_val as *mut u8).add(target) = 0;
            dm_str_set_heap_len(sr, target);
            return;
        }
        // Shared Heap: COW detach to SSO (if fits) or fresh Heap, then release old ref.
        if target <= DM_SSO_MAX {
            let mut out = DmString {
                _align: [],
                raw: [0u8; DM_STR_SIZE],
            };
            if target > 0 {
                ptr::copy_nonoverlapping(ptr_val, out.raw.as_mut_ptr(), target);
            }
            out.raw[target] = 0;
            out.raw[DM_SSO_MAX] = (DM_SSO_MAX - target) as u8;
            dm_heap_hdr_release(hdr);
            *sr = out;
            return;
        }
        let new_cap = if target < 32 { 32 } else { target };
        let dst = dm_heap_str_alloc(new_cap, "dm_rt_string_truncate");
        ptr::copy_nonoverlapping(ptr_val, dst, target);
        *dst.add(target) = 0;
        dm_heap_hdr_release(hdr);
        dm_str_write_ptr_len(sr, dst, target, DM_TAG_HEAP);
        return;
    }

    // DM_TAG_STATIC or DM_TAG_REGION: NEVER mutate in place or read ptr - 16.
    if target <= DM_SSO_MAX {
        let mut out = DmString {
            _align: [],
            raw: [0u8; DM_STR_SIZE],
        };
        if target > 0 && !ptr_val.is_null() {
            ptr::copy_nonoverlapping(ptr_val, out.raw.as_mut_ptr(), target);
        }
        out.raw[target] = 0;
        out.raw[DM_SSO_MAX] = (DM_SSO_MAX - target) as u8;
        *sr = out;
        return;
    }
    let new_cap = if target < 32 { 32 } else { target };
    let dst = dm_heap_str_alloc(new_cap, "dm_rt_string_truncate");
    if !ptr_val.is_null() {
        ptr::copy_nonoverlapping(ptr_val, dst, target);
    } else {
        ptr::write_bytes(dst, 0, target);
    }
    *dst.add(target) = 0;
    dm_str_write_ptr_len(sr, dst, target, DM_TAG_HEAP);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_len(s: *const DmStr) -> usize {
    (*s).len
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_is_empty(s: *const DmStr) -> bool {
    (*s).len == 0
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_is_blank(s: *const DmStr) -> bool {
    dm_str_is_blank(*s)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_eq(a: *const DmStr, b: *const DmStr) -> bool {
    dm_str_eq(*a, *b)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_trim(out: *mut DmStr, s: *const DmStr) {
    *out = dm_str_trim(*s);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_starts_with(s: *const DmStr, p: *const DmStr) -> bool {
    dm_str_starts_with(*s, *p)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_ends_with(s: *const DmStr, suf: *const DmStr) -> bool {
    dm_str_ends_with(*s, *suf)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_contains(s: *const DmStr, n: *const DmStr) -> bool {
    dm_str_contains(*s, *n)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_index_of_char(s: *const DmStr, ch: i32) -> i64 {
    dm_str_index_of_char(*s, ch)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_index_of_str(
    haystack: *const DmStr,
    needle: *const DmStr,
) -> i64 {
    dm_find_sub((*haystack).as_slice(), (*needle).as_slice())
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_rindex_of_char(s: *const DmStr, ch: i32) -> i64 {
    let sr = *s;
    if sr.len == 0 {
        return -1;
    }
    if (ch as u32) <= 0x7F {
        return match sr.as_slice().iter().rposition(|&b| b == ch as u8) {
            Some(i) => i as i64,
            None => -1,
        };
    }
    let mut utf8 = [0u8; 4];
    let n = dm_encode_utf8_char(ch, &mut utf8);
    if n == 0 {
        return -1;
    }
    dm_rfind_sub(sr.as_slice(), &utf8[..n])
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_rindex_of_str(
    haystack: *const DmStr,
    needle: *const DmStr,
) -> i64 {
    dm_rfind_sub((*haystack).as_slice(), (*needle).as_slice())
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_strip_prefix(
    out: *mut DmStr,
    s: *const DmStr,
    prefix: *const DmStr,
) {
    if out.is_null() || s.is_null() {
        return;
    }
    if !prefix.is_null() && dm_rt_str_starts_with(s, prefix) {
        let plen = (*prefix).len;
        (*out).ptr = if plen == 0 || (*s).ptr.is_null() {
            (*s).ptr
        } else {
            (*s).ptr.add(plen)
        };
        (*out).len = (*s).len - plen;
    } else {
        *out = *s;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_strip_suffix(
    out: *mut DmStr,
    s: *const DmStr,
    suffix: *const DmStr,
) {
    if dm_rt_str_ends_with(s, suffix) {
        (*out).ptr = (*s).ptr;
        (*out).len = (*s).len - (*suffix).len;
    } else {
        *out = *s;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_slice(
    out: *mut DmStr,
    s: *const DmStr,
    start: usize,
    end: usize,
) {
    *out = dm_str_slice(*s, start, end);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_take_chars(out: *mut DmStr, s: *const DmStr, n: usize) {
    *out = dm_str_take_chars(*s, n);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_byte_at(s: *const DmStr, idx: usize) -> u8 {
    dm_str_byte_at(*s, idx)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_to_string(out: *mut DmString, s: *const DmStr) {
    *out = dm_string_from_bytes((*s).ptr as *const c_char, (*s).len);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_upcase(out: *mut DmString, s: *const DmStr) {
    *out = dm_str_upcase(*s);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_downcase(out: *mut DmString, s: *const DmStr) {
    *out = dm_str_downcase(*s);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_parse_i64(s: *const DmStr) -> i64 {
    dm_str_parse_i64(*s)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_concat(out: *mut DmString, a: *const DmStr, b: *const DmStr) {
    *out = dm_str_concat(*a, *b);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_eq_ci(a: *const DmStr, b: *const DmStr) -> bool {
    let sa = (*a).as_slice();
    let sb = (*b).as_slice();
    if sa.len() != sb.len() {
        return false;
    }
    sa.iter()
        .zip(sb.iter())
        .all(|(&ca, &cb)| ca.eq_ignore_ascii_case(&cb))
}

#[cfg(test)]
mod cow_tests {
    use super::*;
    use core::ffi::c_void;
    use crate::mem::{dm_region_alloc_string, dm_region_free, dm_region_new};
    use std::thread;

    unsafe fn assert_nul_terminated(s: &DmString) {
        let view = dm_string_as_str(s);
        let cstr = dm_string_as_cstr(s) as *const u8;
        assert_eq!(cstr, view.ptr);
        assert_eq!(*cstr.add(view.len), 0, "missing trailing NUL");
    }

    unsafe fn as_bytes(s: &DmString) -> &[u8] {
        dm_string_as_str(s).as_slice()
    }

    unsafe fn heap_header(s: &DmString) -> &'static DmHeapStrHeader {
        assert_eq!(s.raw[DM_SSO_MAX], DM_TAG_HEAP);
        let (p, _) = dm_str_read_ptr_len(s);
        &*(p as *const DmHeapStrHeader).sub(1)
    }

    fn mk_str(s: &str) -> DmStr {
        DmStr {
            ptr: s.as_ptr(),
            len: s.len(),
        }
    }

    #[test]
    fn test_sso_inline_and_boundary_promotion() {
        unsafe {
            let mut s = DmString::empty();
            dm_rt_string_new(&mut s);
            assert_eq!(s.raw[DM_SSO_MAX], DM_SSO_MAX as u8);
            assert_eq!(as_bytes(&s), b"");
            assert_nul_terminated(&s);

            // with_capacity <= DM_SSO_MAX (including negative and exact boundary) stays SSO
            for cap in [-100i64, -1, 0, 1, DM_SSO_MAX as i64] {
                let mut sc = DmString::empty();
                dm_rt_string_with_capacity(&mut sc, cap);
                assert_eq!(sc.raw[DM_SSO_MAX], DM_SSO_MAX as u8);
                assert_eq!(as_bytes(&sc), b"");
                assert_nul_terminated(&sc);
                dm_rt_string_drop(&mut sc);
            }

            // with_capacity > DM_SSO_MAX allocates Heap with cap = max(cap, 32)
            let mut sh1 = DmString::empty();
            dm_rt_string_with_capacity(&mut sh1, (DM_SSO_MAX + 1) as i64);
            assert_eq!(sh1.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(heap_header(&sh1).rc.load(Ordering::Acquire), 1);
            assert_eq!(heap_header(&sh1).cap, 32);
            assert_eq!(as_bytes(&sh1), b"");
            assert_nul_terminated(&sh1);
            dm_rt_string_drop(&mut sh1);

            let mut sh2 = DmString::empty();
            dm_rt_string_with_capacity(&mut sh2, 100);
            assert_eq!(sh2.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(heap_header(&sh2).cap, 100);
            assert_nul_terminated(&sh2);
            dm_rt_string_drop(&mut sh2);

            // Push 1..=DM_SSO_MAX bytes inline on stack (zero heap allocs)
            let mut expected = Vec::new();
            for i in 0..DM_SSO_MAX {
                let b = b'a' + (i as u8 % 26);
                dm_rt_string_push_byte(&mut s, b);
                expected.push(b);
                assert_eq!(s.raw[DM_SSO_MAX], (DM_SSO_MAX - (i + 1)) as u8);
                assert_eq!(as_bytes(&s), expected.as_slice());
                assert_nul_terminated(&s);
            }
            // Exact DM_SSO_MAX (23B on 64-bit) is still SSO with tag == 0 (which is also NUL)
            assert_eq!(s.raw[DM_SSO_MAX], 0);
            assert_eq!(dm_string_as_str(&s).len, DM_SSO_MAX);
            assert_nul_terminated(&s);

            // 24th byte promotes cleanly to Heap (cap == 32, rc == 1)
            dm_rt_string_push_byte(&mut s, b'!');
            expected.push(b'!');
            assert_eq!(s.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(heap_header(&s).rc.load(Ordering::Acquire), 1);
            assert_eq!(heap_header(&s).cap, 32);
            assert_eq!(as_bytes(&s), expected.as_slice());
            assert_nul_terminated(&s);

            dm_rt_string_drop(&mut s);
        }
    }

    #[test]
    fn test_static_cow_mutation() {
        unsafe {
            // Static + short push -> SSO (0 heap allocs), original untouched
            let lit = b"hello\0";
            let mut s = dm_string_from_static(lit.as_ptr() as *const c_char, 5);
            assert_eq!(s.raw[DM_SSO_MAX], DM_TAG_STATIC);
            let add = mk_str(" world");
            dm_rt_string_push_str(&mut s, &add);
            assert!((s.raw[DM_SSO_MAX] as usize) <= DM_SSO_MAX);
            assert_eq!(as_bytes(&s), b"hello world");
            assert_nul_terminated(&s);
            assert_eq!(lit, b"hello\0");
            dm_rt_string_drop(&mut s);

            // Static + long push -> Heap (rc == 1), original untouched
            let mut s2 = dm_string_from_static(lit.as_ptr() as *const c_char, 5);
            let long_add = mk_str(" — this pushes well past twenty-three bytes!");
            dm_rt_string_push_str(&mut s2, &long_add);
            assert_eq!(s2.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(heap_header(&s2).rc.load(Ordering::Acquire), 1);
            assert_eq!(
                as_bytes(&s2),
                b"hello \xE2\x80\x94 this pushes well past twenty-three bytes!"
            );
            assert_nul_terminated(&s2);
            assert_eq!(lit, b"hello\0");
            dm_rt_string_drop(&mut s2);

            // Static truncate (to SSO and to Heap)
            let long_lit = b"0123456789abcdefghijklmnopqrstuvwxyz____\0";
            let mut st1 = dm_string_from_static(long_lit.as_ptr() as *const c_char, 40);
            dm_rt_string_truncate(&mut st1, 10);
            assert!((st1.raw[DM_SSO_MAX] as usize) <= DM_SSO_MAX);
            assert_eq!(as_bytes(&st1), b"0123456789");
            assert_nul_terminated(&st1);
            dm_rt_string_drop(&mut st1);

            let mut st2 = dm_string_from_static(long_lit.as_ptr() as *const c_char, 40);
            dm_rt_string_truncate(&mut st2, 30);
            assert_eq!(st2.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(as_bytes(&st2), &long_lit[..30]);
            assert_nul_terminated(&st2);
            dm_rt_string_drop(&mut st2);

            // Static reserve and clear
            let mut sr = dm_string_from_static(lit.as_ptr() as *const c_char, 5);
            dm_rt_string_reserve(&mut sr, 40);
            assert_eq!(sr.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert!(heap_header(&sr).cap >= 45);
            assert_eq!(as_bytes(&sr), b"hello");
            assert_nul_terminated(&sr);
            dm_rt_string_drop(&mut sr);

            let mut sc = dm_string_from_static(lit.as_ptr() as *const c_char, 5);
            dm_rt_string_clear(&mut sc);
            assert_eq!(sc.raw[DM_SSO_MAX], DM_SSO_MAX as u8);
            assert_eq!(as_bytes(&sc), b"");
            assert_nul_terminated(&sc);
            assert_eq!(lit, b"hello\0");
            dm_rt_string_drop(&mut sc);
        }
    }

    #[test]
    fn test_region_cow_mutation_no_header_access() {
        unsafe {
            let reg = dm_region_new(4096);
            let orig = dm_region_alloc_string(reg, mk_str("arena"));
            assert_eq!(orig.raw[DM_SSO_MAX], DM_TAG_REGION);
            let orig_ptr = dm_string_as_str(&orig).ptr;

            // Region + short push -> SSO, arena untouched
            let mut s1 = orig;
            let add1 = mk_str("_ok");
            dm_rt_string_push_str(&mut s1, &add1);
            assert!((s1.raw[DM_SSO_MAX] as usize) <= DM_SSO_MAX);
            assert_eq!(as_bytes(&s1), b"arena_ok");
            assert_nul_terminated(&s1);
            assert_eq!(core::slice::from_raw_parts(orig_ptr, 6), b"arena\0");
            dm_rt_string_drop(&mut s1);

            // Region + long push -> Heap, arena untouched
            let mut s2 = orig;
            let add2 = mk_str("_with_a_very_long_suffix_past_sso");
            dm_rt_string_push_str(&mut s2, &add2);
            assert_eq!(s2.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(heap_header(&s2).rc.load(Ordering::Acquire), 1);
            assert_eq!(as_bytes(&s2), b"arena_with_a_very_long_suffix_past_sso");
            assert_nul_terminated(&s2);
            assert_eq!(core::slice::from_raw_parts(orig_ptr, 6), b"arena\0");
            dm_rt_string_drop(&mut s2);

            // Region push_byte, clear, reserve, truncate
            let mut s3 = orig;
            dm_rt_string_push_byte(&mut s3, b'!');
            assert_eq!(as_bytes(&s3), b"arena!");
            assert_nul_terminated(&s3);
            dm_rt_string_drop(&mut s3);

            let mut s4 = orig;
            dm_rt_string_reserve(&mut s4, 50);
            assert_eq!(s4.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert!(heap_header(&s4).cap >= 55);
            assert_eq!(as_bytes(&s4), b"arena");
            assert_nul_terminated(&s4);
            dm_rt_string_drop(&mut s4);

            let mut s5 = dm_region_alloc_string(
                reg,
                mk_str("abcdefghijklmnopqrstuvwxyz0123456789"),
            );
            let s5_orig_ptr = dm_string_as_str(&s5).ptr;
            dm_rt_string_truncate(&mut s5, 28);
            assert_eq!(s5.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(as_bytes(&s5), b"abcdefghijklmnopqrstuvwxyz01");
            assert_nul_terminated(&s5);
            assert_eq!(*s5_orig_ptr.add(28), b'2');
            dm_rt_string_drop(&mut s5);

            let mut s6 = orig;
            dm_rt_string_clear(&mut s6);
            assert_eq!(s6.raw[DM_SSO_MAX], DM_SSO_MAX as u8);
            assert_eq!(as_bytes(&s6), b"");
            assert_nul_terminated(&s6);
            assert_eq!(core::slice::from_raw_parts(orig_ptr, 6), b"arena\0");

            dm_region_free(reg);
        }
    }

    #[cfg(unix)]
    #[test]
    fn test_region_and_static_guard_page_never_reads_header_or_mutates() {
        use crate::os::dm_os_page_size;
        use crate::sys::{dm_sys_mmap, dm_sys_mprotect, dm_sys_munmap};

        unsafe {
            let page = dm_os_page_size();
            let total = page * 2;
            // PROT_READ | PROT_WRITE = 3, MAP_PRIVATE | MAP_ANON = 2 | 4 = 6
            let base = dm_sys_mmap(total, 3, 6, -1, 0) as *mut u8;
            assert!(!base.is_null());

            // Put string payload at exact start of page 1 so `ptr - 16` lies in page 0!
            let payload = b"guard_page_region_string_over_23_bytes!\0";
            let data = base.add(page as usize);
            ptr::copy_nonoverlapping(payload.as_ptr(), data, payload.len());

            // Page 0 = PROT_NONE (0): any read of `ptr - 16` immediately SIGSEGVs.
            assert_eq!(dm_sys_mprotect(base as *mut c_void, page, 0), 0);
            // Page 1 = PROT_READ (1): any in-place write immediately SIGSEGVs.
            assert_eq!(dm_sys_mprotect(data as *mut c_void, page, 1), 0);

            for tag in [DM_TAG_REGION, DM_TAG_STATIC] {
                let mut base_str = DmString::empty();
                dm_str_write_ptr_len(&mut base_str, data, payload.len() - 1, tag);

                // push_str (including self-aliasing!)
                let mut s1 = base_str;
                let view = dm_string_as_str(&s1);
                dm_rt_string_push_str(&mut s1, &view);
                assert_eq!(s1.raw[DM_SSO_MAX], DM_TAG_HEAP);
                assert_eq!(as_bytes(&s1).len(), (payload.len() - 1) * 2);
                assert_nul_terminated(&s1);
                dm_rt_string_drop(&mut s1);

                // push_byte
                let mut s2 = base_str;
                dm_rt_string_push_byte(&mut s2, b'X');
                assert_eq!(s2.raw[DM_SSO_MAX], DM_TAG_HEAP);
                assert!(as_bytes(&s2).ends_with(b"!X"));
                assert_nul_terminated(&s2);
                dm_rt_string_drop(&mut s2);

                // reserve
                let mut s3 = base_str;
                dm_rt_string_reserve(&mut s3, 128);
                assert_eq!(s3.raw[DM_SSO_MAX], DM_TAG_HEAP);
                assert_eq!(as_bytes(&s3), &payload[..payload.len() - 1]);
                assert_nul_terminated(&s3);
                dm_rt_string_drop(&mut s3);

                // truncate to Heap and to SSO
                let mut s4 = base_str;
                dm_rt_string_truncate(&mut s4, 26);
                assert_eq!(s4.raw[DM_SSO_MAX], DM_TAG_HEAP);
                assert_eq!(as_bytes(&s4), &payload[..26]);
                assert_nul_terminated(&s4);
                dm_rt_string_drop(&mut s4);

                let mut s5 = base_str;
                dm_rt_string_truncate(&mut s5, 10);
                assert!((s5.raw[DM_SSO_MAX] as usize) <= DM_SSO_MAX);
                assert_eq!(as_bytes(&s5), &payload[..10]);
                assert_nul_terminated(&s5);
                dm_rt_string_drop(&mut s5);

                // clear
                let mut s6 = base_str;
                dm_rt_string_clear(&mut s6);
                assert_eq!(s6.raw[DM_SSO_MAX], DM_SSO_MAX as u8);
                assert_eq!(as_bytes(&s6), b"");
                assert_nul_terminated(&s6);

                // drop original tagged string (must NOT read header or free)
                let mut s7 = dm_string_clone(&base_str);
                dm_rt_string_drop(&mut s7);
            }

            assert_eq!(dm_sys_munmap(base as *mut c_void, total), 0);
        }
    }

    #[test]
    fn test_shared_heap_arc_cow() {
        unsafe {
            let text = "shared heap string exceeding twenty-three bytes";
            let mut orig = dm_string_from_bytes(text.as_ptr() as *const c_char, text.len());
            assert_eq!(orig.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(heap_header(&orig).rc.load(Ordering::Acquire), 1);

            // Clone bumps rc to 2
            let mut copy = DmString::empty();
            dm_rt_string_clone(&mut copy, &orig);
            assert_eq!(heap_header(&orig).rc.load(Ordering::Acquire), 2);
            assert_eq!(dm_string_as_str(&orig).ptr, dm_string_as_str(&copy).ptr);

            // Mutating copy detaches via COW; orig remains untouched with rc == 1
            let suffix = mk_str(" + mutated");
            dm_rt_string_push_str(&mut copy, &suffix);
            assert_eq!(heap_header(&orig).rc.load(Ordering::Acquire), 1);
            assert_eq!(heap_header(&copy).rc.load(Ordering::Acquire), 1);
            assert_ne!(dm_string_as_str(&orig).ptr, dm_string_as_str(&copy).ptr);
            assert_eq!(as_bytes(&orig), text.as_bytes());
            assert_eq!(
                as_bytes(&copy),
                b"shared heap string exceeding twenty-three bytes + mutated"
            );
            assert_nul_terminated(&orig);
            assert_nul_terminated(&copy);

            // Clone again and test COW on push_byte, reserve, truncate (Heap & SSO), clear
            let mut c_byte = dm_string_clone(&orig);
            dm_rt_string_push_byte(&mut c_byte, b'!');
            assert_eq!(heap_header(&orig).rc.load(Ordering::Acquire), 1);
            assert_eq!(as_bytes(&orig), text.as_bytes());
            assert!(as_bytes(&c_byte).ends_with(b"bytes!"));
            assert_nul_terminated(&c_byte);
            dm_rt_string_drop(&mut c_byte);

            let mut c_res = dm_string_clone(&orig);
            dm_rt_string_reserve(&mut c_res, 10);
            assert_eq!(heap_header(&orig).rc.load(Ordering::Acquire), 1);
            assert_eq!(heap_header(&c_res).rc.load(Ordering::Acquire), 1);
            assert_ne!(dm_string_as_str(&orig).ptr, dm_string_as_str(&c_res).ptr);
            assert!(heap_header(&c_res).cap >= text.len() + 10);
            assert_eq!(as_bytes(&c_res), text.as_bytes());
            assert_nul_terminated(&c_res);
            dm_rt_string_drop(&mut c_res);

            let mut c_trunc_heap = dm_string_clone(&orig);
            dm_rt_string_truncate(&mut c_trunc_heap, 30);
            assert_eq!(heap_header(&orig).rc.load(Ordering::Acquire), 1);
            assert_eq!(c_trunc_heap.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(as_bytes(&c_trunc_heap), &text.as_bytes()[..30]);
            assert_nul_terminated(&c_trunc_heap);
            dm_rt_string_drop(&mut c_trunc_heap);

            let mut c_trunc_sso = dm_string_clone(&orig);
            dm_rt_string_truncate(&mut c_trunc_sso, 6);
            assert_eq!(heap_header(&orig).rc.load(Ordering::Acquire), 1);
            assert!((c_trunc_sso.raw[DM_SSO_MAX] as usize) <= DM_SSO_MAX);
            assert_eq!(as_bytes(&c_trunc_sso), b"shared");
            assert_nul_terminated(&c_trunc_sso);
            dm_rt_string_drop(&mut c_trunc_sso);

            let mut c_clear = dm_string_clone(&orig);
            dm_rt_string_clear(&mut c_clear);
            assert_eq!(heap_header(&orig).rc.load(Ordering::Acquire), 1);
            assert_eq!(c_clear.raw[DM_SSO_MAX], DM_SSO_MAX as u8);
            assert_eq!(as_bytes(&c_clear), b"");
            assert_eq!(as_bytes(&orig), text.as_bytes());
            assert_nul_terminated(&c_clear);

            // Empty preallocated Heap cloned then pushed
            let mut pre = DmString::empty();
            dm_rt_string_with_capacity(&mut pre, 64);
            let mut pre_clone = dm_string_clone(&pre);
            let hi = mk_str("hi");
            dm_rt_string_push_str(&mut pre_clone, &hi);
            assert_eq!(as_bytes(&pre), b"");
            assert_eq!(as_bytes(&pre_clone), b"hi");
            assert_eq!(heap_header(&pre).rc.load(Ordering::Acquire), 1);
            assert_eq!(heap_header(&pre_clone).rc.load(Ordering::Acquire), 1);
            assert_nul_terminated(&pre);
            assert_nul_terminated(&pre_clone);
            dm_rt_string_drop(&mut pre);
            dm_rt_string_drop(&mut pre_clone);

            dm_rt_string_drop(&mut orig);
            dm_rt_string_drop(&mut copy);
        }
    }

    #[test]
    fn test_multithreaded_arc_clone_drop_mutate_stress() {
        unsafe {
            let base_text = "multithreaded_cow_stress_payload_exceeding_sso_limit_2026";
            for round in 0..64 {
                let mut shared =
                    dm_string_from_bytes(base_text.as_ptr() as *const c_char, base_text.len());
                let mut handles = Vec::with_capacity(8);
                for tid in 0..8usize {
                    let cloned = dm_string_clone(&shared);
                    // Pass raw bytes across thread boundary (DmString is Copy, ARC-backed)
                    let raw = cloned.raw;
                    handles.push(thread::spawn(move || {
                        let mut local = DmString { _align: [], raw };
                        let mut extra_clone = dm_string_clone(&local);
                        if (tid + round) % 3 == 0 {
                            let tag = format!("_t{tid}_r{round}");
                            let v = DmStr {
                                ptr: tag.as_ptr(),
                                len: tag.len(),
                            };
                            dm_rt_string_push_str(&mut local, &v);
                            assert_nul_terminated(&local);
                            assert!(as_bytes(&local).starts_with(base_text.as_bytes()));
                            assert!(as_bytes(&local).ends_with(tag.as_bytes()));
                        } else if (tid + round) % 3 == 1 {
                            dm_rt_string_truncate(&mut local, 12);
                            assert_eq!(as_bytes(&local), &base_text.as_bytes()[..12]);
                            assert_nul_terminated(&local);
                            dm_rt_string_reserve(&mut local, 40);
                            dm_rt_string_push_i64(&mut local, tid as i64);
                            assert_nul_terminated(&local);
                        } else {
                            dm_rt_string_clear(&mut local);
                            assert_eq!(as_bytes(&local), b"");
                            assert_nul_terminated(&local);
                        }
                        assert_eq!(as_bytes(&extra_clone), base_text.as_bytes());
                        assert_nul_terminated(&extra_clone);
                        dm_rt_string_drop(&mut extra_clone);
                        dm_rt_string_drop(&mut local);
                    }));
                }
                // Drop main thread's reference concurrently while workers run!
                dm_rt_string_drop(&mut shared);
                for h in handles {
                    h.join().unwrap();
                }
            }
        }
    }

    #[test]
    fn test_self_aliasing_all_representations() {
        unsafe {
            // 1. SSO inline self-push & subslice push
            let mut s = DmString::empty();
            dm_rt_string_new(&mut s);
            let seed = mk_str("abcd");
            dm_rt_string_push_str(&mut s, &seed);
            let v = dm_string_as_str(&s);
            dm_rt_string_push_str(&mut s, &v);
            assert!((s.raw[DM_SSO_MAX] as usize) <= DM_SSO_MAX);
            assert_eq!(as_bytes(&s), b"abcdabcd");
            assert_nul_terminated(&s);

            let sub = dm_str_slice(dm_string_as_str(&s), 2, 7);
            dm_rt_string_push_str(&mut s, &sub);
            assert!((s.raw[DM_SSO_MAX] as usize) <= DM_SSO_MAX);
            assert_eq!(as_bytes(&s), b"abcdabcdcdabc");
            assert_nul_terminated(&s);

            // 2. SSO -> Heap promotion via self-push (13 + 13 = 26 > 23)
            let v2 = dm_string_as_str(&s);
            dm_rt_string_push_str(&mut s, &v2);
            assert_eq!(s.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(as_bytes(&s), b"abcdabcdcdabcabcdabcdcdabc");
            assert_nul_terminated(&s);

            // 3. Unique Heap self-push across multiple reallocs (26 -> 52 -> 104 -> 208 -> 416 -> 832)
            let mut expected = b"abcdabcdcdabcabcdabcdcdabc".to_vec();
            for _ in 0..5 {
                let cur = dm_string_as_str(&s);
                dm_rt_string_push_str(&mut s, &cur);
                let clone_exp = expected.clone();
                expected.extend_from_slice(&clone_exp);
                assert_eq!(as_bytes(&s), expected.as_slice());
                assert_nul_terminated(&s);
            }
            // Subslice self-push across realloc
            let target_cap = heap_header(&s).cap;
            let fill_len = target_cap - dm_string_as_str(&s).len + 10;
            let sub_grow = dm_str_slice(dm_string_as_str(&s), 7, 7 + fill_len);
            let expected_sub = expected[7..7 + fill_len].to_vec();
            dm_rt_string_push_str(&mut s, &sub_grow);
            expected.extend_from_slice(&expected_sub);
            assert_eq!(as_bytes(&s), expected.as_slice());
            assert_nul_terminated(&s);

            // 4. Shared Heap COW detach self-push & subslice self-push
            let mut orig = dm_string_clone(&s);
            let cur_shared = dm_string_as_str(&s);
            dm_rt_string_push_str(&mut s, &cur_shared);
            assert_eq!(as_bytes(&orig), expected.as_slice());
            assert_eq!(heap_header(&orig).rc.load(Ordering::Acquire), 1);
            assert_eq!(heap_header(&s).rc.load(Ordering::Acquire), 1);
            let mut doubled = expected.clone();
            doubled.extend_from_slice(&expected);
            assert_eq!(as_bytes(&s), doubled.as_slice());
            assert_nul_terminated(&s);
            assert_nul_terminated(&orig);
            dm_rt_string_drop(&mut s);
            dm_rt_string_drop(&mut orig);

            // 5. Unique Heap in-place self-push (no realloc)
            let mut pre = DmString::empty();
            dm_rt_string_with_capacity(&mut pre, 64);
            let p_ptr = dm_string_as_str(&pre).ptr;
            let hello = mk_str("hello!");
            dm_rt_string_push_str(&mut pre, &hello);
            let v_pre = dm_string_as_str(&pre);
            dm_rt_string_push_str(&mut pre, &v_pre);
            assert_eq!(dm_string_as_str(&pre).ptr, p_ptr);
            assert_eq!(as_bytes(&pre), b"hello!hello!");
            assert_nul_terminated(&pre);
            dm_rt_string_drop(&mut pre);

            // 6. Static self-push (short -> SSO, long -> Heap)
            let short_lit = b"xyz\0";
            let mut st_short = dm_string_from_static(short_lit.as_ptr() as *const c_char, 3);
            let vs = dm_string_as_str(&st_short);
            dm_rt_string_push_str(&mut st_short, &vs);
            assert!((st_short.raw[DM_SSO_MAX] as usize) <= DM_SSO_MAX);
            assert_eq!(as_bytes(&st_short), b"xyzxyz");
            assert_nul_terminated(&st_short);

            let med_lit = b"0123456789abcdef\0";
            let mut st_long = dm_string_from_static(med_lit.as_ptr() as *const c_char, 16);
            let vl = dm_string_as_str(&st_long);
            dm_rt_string_push_str(&mut st_long, &vl);
            assert_eq!(st_long.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(as_bytes(&st_long), b"0123456789abcdef0123456789abcdef");
            assert_nul_terminated(&st_long);
            dm_rt_string_drop(&mut st_long);

            // 7. Region self-push (short -> SSO, long -> Heap)
            let reg = dm_region_new(4096);
            let mut rg_short = dm_region_alloc_string(reg, mk_str("reg!"));
            let vrs = dm_string_as_str(&rg_short);
            dm_rt_string_push_str(&mut rg_short, &vrs);
            assert!((rg_short.raw[DM_SSO_MAX] as usize) <= DM_SSO_MAX);
            assert_eq!(as_bytes(&rg_short), b"reg!reg!");
            assert_nul_terminated(&rg_short);

            let mut rg_long = dm_region_alloc_string(reg, mk_str("region_16_bytes!"));
            let vrl = dm_string_as_str(&rg_long);
            dm_rt_string_push_str(&mut rg_long, &vrl);
            assert_eq!(rg_long.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(as_bytes(&rg_long), b"region_16_bytes!region_16_bytes!");
            assert_nul_terminated(&rg_long);
            dm_rt_string_drop(&mut rg_long);
            dm_region_free(reg);
        }
    }

    #[test]
    fn test_push_primitives_clear_reserve_truncate() {
        unsafe {
            let mut s = DmString::empty();
            dm_rt_string_new(&mut s);

            // push_char: ASCII, 2-byte, 3-byte, 4-byte, invalid negative & surrogate -> U+FFFD
            dm_rt_string_push_char(&mut s, b'A' as i32);
            assert_nul_terminated(&s);
            dm_rt_string_push_char(&mut s, 0x00E9); // é (2 bytes)
            assert_nul_terminated(&s);
            dm_rt_string_push_char(&mut s, 0x20AC); // € (3 bytes)
            assert_nul_terminated(&s);
            dm_rt_string_push_char(&mut s, 0x1F600); // 😀 (4 bytes)
            assert_nul_terminated(&s);
            dm_rt_string_push_char(&mut s, -1); // invalid -> U+FFFD
            assert_nul_terminated(&s);
            dm_rt_string_push_char(&mut s, 0xD800); // surrogate -> U+FFFD
            assert_nul_terminated(&s);
            dm_rt_string_push_char(&mut s, 0x11_0000); // > max -> U+FFFD
            assert_nul_terminated(&s);
            assert_eq!(
                core::str::from_utf8(as_bytes(&s)).unwrap(),
                "Aé€😀\u{FFFD}\u{FFFD}\u{FFFD}"
            );

            // clear on SSO
            dm_rt_string_clear(&mut s);
            assert_eq!(as_bytes(&s), b"");
            assert_nul_terminated(&s);

            // push_i64, push_u64, push_i128, push_u128, push_f64, push_bool
            dm_rt_string_push_i64(&mut s, i64::MIN);
            assert_nul_terminated(&s);
            dm_rt_string_push_byte(&mut s, b',');
            dm_rt_string_push_i64(&mut s, 0);
            dm_rt_string_push_byte(&mut s, b',');
            dm_rt_string_push_u64(&mut s, u64::MAX);
            dm_rt_string_push_byte(&mut s, b',');
            dm_rt_string_push_i128(&mut s, 0, i64::MIN); // i128::MIN
            dm_rt_string_push_byte(&mut s, b',');
            dm_rt_string_push_u128(&mut s, u64::MAX, u64::MAX); // u128::MAX
            dm_rt_string_push_byte(&mut s, b',');
            dm_rt_string_push_f64(&mut s, 1.5);
            dm_rt_string_push_byte(&mut s, b',');
            dm_rt_string_push_bool(&mut s, 1);
            dm_rt_string_push_byte(&mut s, b',');
            dm_rt_string_push_bool(&mut s, 0);
            assert_nul_terminated(&s);
            assert_eq!(
                core::str::from_utf8(as_bytes(&s)).unwrap(),
                "-9223372036854775808,0,18446744073709551615,-170141183460469231731687303715884105728,340282366920938463463374607431768211455,1.5,true,false"
            );

            // Unique Heap clear preserves capacity & buffer pointer
            let heap_ptr = dm_string_as_str(&s).ptr;
            let heap_cap = heap_header(&s).cap;
            dm_rt_string_clear(&mut s);
            assert_eq!(s.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert_eq!(dm_string_as_str(&s).ptr, heap_ptr);
            assert_eq!(heap_header(&s).cap, heap_cap);
            assert_eq!(as_bytes(&s), b"");
            assert_nul_terminated(&s);

            // Unique Heap truncate clamps negative & >len and preserves capacity
            let abc = mk_str("0123456789");
            dm_rt_string_push_str(&mut s, &abc);
            dm_rt_string_truncate(&mut s, 999);
            assert_eq!(as_bytes(&s), b"0123456789");
            dm_rt_string_truncate(&mut s, 4);
            assert_eq!(as_bytes(&s), b"0123");
            assert_eq!(dm_string_as_str(&s).ptr, heap_ptr);
            assert_eq!(heap_header(&s).cap, heap_cap);
            assert_nul_terminated(&s);
            dm_rt_string_truncate(&mut s, -50);
            assert_eq!(as_bytes(&s), b"");
            assert_eq!(dm_string_as_str(&s).ptr, heap_ptr);
            assert_nul_terminated(&s);

            // Reserve negative / zero / fitting within cap are no-ops
            dm_rt_string_reserve(&mut s, -10);
            dm_rt_string_reserve(&mut s, 0);
            dm_rt_string_reserve(&mut s, (heap_cap / 2) as i64);
            assert_eq!(dm_string_as_str(&s).ptr, heap_ptr);
            assert_eq!(heap_header(&s).cap, heap_cap);
            // Reserve beyond cap grows Heap
            dm_rt_string_reserve(&mut s, (heap_cap + 500) as i64);
            assert!(heap_header(&s).cap >= heap_cap + 500);
            assert_nul_terminated(&s);
            dm_rt_string_drop(&mut s);

            // SSO reserve within DM_SSO_MAX is no-op; beyond DM_SSO_MAX promotes to Heap
            let mut sso = DmString::empty();
            dm_rt_string_new(&mut sso);
            let short = mk_str("abc");
            dm_rt_string_push_str(&mut sso, &short);
            dm_rt_string_reserve(&mut sso, (DM_SSO_MAX - 3) as i64);
            assert!((sso.raw[DM_SSO_MAX] as usize) <= DM_SSO_MAX);
            assert_eq!(as_bytes(&sso), b"abc");
            dm_rt_string_reserve(&mut sso, (DM_SSO_MAX - 2) as i64);
            assert_eq!(sso.raw[DM_SSO_MAX], DM_TAG_HEAP);
            assert!(heap_header(&sso).cap >= 32);
            assert_eq!(as_bytes(&sso), b"abc");
            assert_nul_terminated(&sso);
            dm_rt_string_drop(&mut sso);

            // SSO truncate clamping
            let mut sso_t = DmString::empty();
            dm_rt_string_new(&mut sso_t);
            let word = mk_str("demantoid");
            dm_rt_string_push_str(&mut sso_t, &word);
            dm_rt_string_truncate(&mut sso_t, 100);
            assert_eq!(as_bytes(&sso_t), b"demantoid");
            dm_rt_string_truncate(&mut sso_t, 5);
            assert_eq!(as_bytes(&sso_t), b"deman");
            assert_nul_terminated(&sso_t);
            dm_rt_string_truncate(&mut sso_t, -1);
            assert_eq!(as_bytes(&sso_t), b"");
            assert_nul_terminated(&sso_t);

            // Null safety checks
            dm_rt_string_new(ptr::null_mut());
            dm_rt_string_with_capacity(ptr::null_mut(), 64);
            dm_rt_string_push_str(ptr::null_mut(), &word);
            dm_rt_string_push_str(&mut sso_t, ptr::null());
            dm_rt_string_push_byte(ptr::null_mut(), b'x');
            dm_rt_string_push_char(ptr::null_mut(), b'x' as i32);
            dm_rt_string_push_i64(ptr::null_mut(), 1);
            dm_rt_string_push_u64(ptr::null_mut(), 1);
            dm_rt_string_push_i128(ptr::null_mut(), 1, 0);
            dm_rt_string_push_u128(ptr::null_mut(), 1, 0);
            dm_rt_string_push_f64(ptr::null_mut(), 1.0);
            dm_rt_string_push_bool(ptr::null_mut(), 1);
            dm_rt_string_clear(ptr::null_mut());
            dm_rt_string_reserve(ptr::null_mut(), 10);
            dm_rt_string_truncate(ptr::null_mut(), 0);
        }
    }
}
