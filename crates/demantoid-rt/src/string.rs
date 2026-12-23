//! `DmString` (24B on 64-bit / 12B on 32-bit SSO + Static + Arc Heap + Region),
//! `DmStr` (borrowed 2-word slice), and `DmStringBuf` (mutable builder with O(1) zero-copy freeze).

use core::ffi::{c_char, c_int, c_void};
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{fence, AtomicUsize, Ordering};

use crate::math::format_f64_g6;
use crate::mem::{
    dm_checked_add_size, dm_grow_cap, dm_oom_abort, dm_str_oob_abort, free, malloc, realloc,
};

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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DmStringBuf {
    pub ptr: *mut u8,
    pub len: usize,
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
    let hdr = malloc(total) as *mut DmHeapStrHeader;
    if hdr.is_null() {
        eprintln!("demantoid: out of memory allocating String ({len} bytes)");
        std::process::abort();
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
            std::process::abort();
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
            free(hdr as *mut c_void);
        } else if (*hdr).rc.fetch_sub(1, Ordering::Release) == 1 {
            fence(Ordering::Acquire);
            free(hdr as *mut c_void);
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
    let hdr = malloc(alloc_bytes) as *mut DmHeapStrHeader;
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

// ==================== DmStringBuf ====================

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_with_capacity(cap: usize) -> DmStringBuf {
    let real_cap = if cap < 32 { 32 } else { cap };
    let total = dm_checked_add_size(
        size_of::<DmHeapStrHeader>(),
        dm_checked_add_size(real_cap, 1, "dm_strbuf_with_capacity"),
        "dm_strbuf_with_capacity",
    );
    let hdr = malloc(total) as *mut DmHeapStrHeader;
    if hdr.is_null() {
        dm_oom_abort("dm_strbuf_with_capacity");
    }
    ptr::write(
        hdr,
        DmHeapStrHeader {
            rc: AtomicUsize::new(1),
            cap: real_cap,
        },
    );
    let data = hdr.add(1) as *mut u8;
    *data = 0;
    DmStringBuf {
        ptr: data,
        len: 0,
        cap: real_cap,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_new() -> DmStringBuf {
    dm_strbuf_with_capacity(32)
}

#[inline(never)]
#[cold]
unsafe fn dm_strbuf_grow(b: *mut DmStringBuf, extra: usize) {
    let buf = &mut *b;
    let needed = dm_checked_add_size(buf.len, extra, "dm_strbuf_grow");
    let new_cap = dm_grow_cap(buf.cap, needed, 32, "dm_strbuf_grow");
    let total = dm_checked_add_size(
        size_of::<DmHeapStrHeader>(),
        dm_checked_add_size(new_cap, 1, "dm_strbuf_grow"),
        "dm_strbuf_grow",
    );
    let old_hdr = if buf.ptr.is_null() {
        ptr::null_mut()
    } else {
        (buf.ptr as *mut DmHeapStrHeader).sub(1)
    };
    let hdr = realloc(old_hdr as *mut c_void, total) as *mut DmHeapStrHeader;
    if hdr.is_null() {
        dm_oom_abort("dm_strbuf_grow");
    }
    if old_hdr.is_null() {
        ptr::write(
            hdr,
            DmHeapStrHeader {
                rc: AtomicUsize::new(1),
                cap: new_cap,
            },
        );
    } else {
        (*hdr).cap = new_cap;
    }
    buf.ptr = hdr.add(1) as *mut u8;
    buf.cap = new_cap;
}

#[inline]
unsafe fn dm_strbuf_reserve(b: *mut DmStringBuf, extra: usize) {
    let buf = &*b;
    if extra > buf.cap - buf.len {
        dm_strbuf_grow(b, extra);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_push_str(b: *mut DmStringBuf, s: DmStr) {
    if b.is_null() || s.len == 0 || s.ptr.is_null() {
        return;
    }
    // Guard against self-aliasing (e.g. `buf.push_str(buf.as_str())`) across realloc.
    let self_offset = {
        let buf = &*b;
        if !buf.ptr.is_null() && buf.cap > 0 {
            let start = buf.ptr as usize;
            let end = start.saturating_add(buf.cap);
            let sp = s.ptr as usize;
            if sp >= start && sp < end {
                Some(sp - start)
            } else {
                None
            }
        } else {
            None
        }
    };
    dm_strbuf_reserve(b, s.len);
    let buf = &mut *b;
    let src = match self_offset {
        Some(off) => buf.ptr.add(off) as *const u8,
        None => s.ptr,
    };
    ptr::copy(src, buf.ptr.add(buf.len), s.len);
    buf.len += s.len;
    *buf.ptr.add(buf.len) = 0;
}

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

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_push_i64(b: *mut DmStringBuf, val: i64) {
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
    dm_strbuf_reserve(b, slice.len());
    let buf = &mut *b;
    ptr::copy_nonoverlapping(slice.as_ptr(), buf.ptr.add(buf.len), slice.len());
    buf.len += slice.len();
    *buf.ptr.add(buf.len) = 0;
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_push_u64(b: *mut DmStringBuf, val: u64) {
    let mut tmp = [0u8; 32];
    let start = dm_fmt_u64_into(&mut tmp, val);
    let slice = &tmp[start..];
    dm_strbuf_reserve(b, slice.len());
    let buf = &mut *b;
    ptr::copy_nonoverlapping(slice.as_ptr(), buf.ptr.add(buf.len), slice.len());
    buf.len += slice.len();
    *buf.ptr.add(buf.len) = 0;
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

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_push_u128(b: *mut DmStringBuf, lo: u64, hi: u64) {
    let val = (lo as u128) | ((hi as u128) << 64);
    let mut tmp = [0u8; 48];
    let start = dm_fmt_u128_into(&mut tmp, val);
    let slice = &tmp[start..];
    dm_strbuf_reserve(b, slice.len());
    let buf = &mut *b;
    ptr::copy_nonoverlapping(slice.as_ptr(), buf.ptr.add(buf.len), slice.len());
    buf.len += slice.len();
    *buf.ptr.add(buf.len) = 0;
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_push_i128(b: *mut DmStringBuf, lo: u64, hi: i64) {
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
    dm_strbuf_reserve(b, slice.len());
    let buf = &mut *b;
    ptr::copy_nonoverlapping(slice.as_ptr(), buf.ptr.add(buf.len), slice.len());
    buf.len += slice.len();
    *buf.ptr.add(buf.len) = 0;
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_push_f64(b: *mut DmStringBuf, val: f64) {
    let s = format_f64_g6(val);
    let view = DmStr {
        ptr: s.as_ptr(),
        len: s.len(),
    };
    dm_strbuf_push_str(b, view);
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_push_bool(b: *mut DmStringBuf, val: c_int) {
    let bytes: &[u8] = if val != 0 { b"true" } else { b"false" };
    dm_strbuf_push_str(
        b,
        DmStr {
            ptr: bytes.as_ptr(),
            len: bytes.len(),
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_push_char(b: *mut DmStringBuf, ch: i32) {
    if (ch as u32) <= 0x7F {
        let len = (*b).len;
        if len >= (*b).cap {
            dm_strbuf_grow(b, 1);
        }
        let buf = &mut *b;
        *buf.ptr.add(len) = ch as u8;
        buf.len = len + 1;
        *buf.ptr.add(len + 1) = 0;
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
    dm_strbuf_push_str(
        b,
        DmStr {
            ptr: utf8.as_ptr(),
            len: n,
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_as_str(b: *const DmStringBuf) -> DmStr {
    let buf = &*b;
    DmStr {
        ptr: if buf.ptr.is_null() {
            c"".as_ptr() as *const u8
        } else {
            buf.ptr
        },
        len: buf.len,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_freeze(b: *mut DmStringBuf) -> DmString {
    let buf = &mut *b;
    if buf.ptr.is_null() {
        buf.len = 0;
        buf.cap = 0;
        return dm_string_from_static(c"".as_ptr(), 0);
    }
    let len = buf.len;
    let hdr = (buf.ptr as *mut DmHeapStrHeader).sub(1);
    let out = if len <= DM_SSO_MAX {
        let mut s = DmString {
            _align: [],
            raw: [0u8; DM_STR_SIZE],
        };
        if len > 0 {
            ptr::copy_nonoverlapping(buf.ptr, s.raw.as_mut_ptr(), len);
        }
        s.raw[len] = 0;
        s.raw[DM_SSO_MAX] = (DM_SSO_MAX - len) as u8;
        free(hdr as *mut c_void);
        s
    } else {
        // True O(1) zero-copy freeze: hand backing buffer directly to DmString.
        (*hdr).rc.store(1, Ordering::Relaxed);
        (*hdr).cap = buf.cap;
        *buf.ptr.add(len) = 0;
        let mut s = DmString::empty();
        dm_str_write_ptr_len(&mut s, buf.ptr, len, DM_TAG_HEAP);
        s
    };
    buf.ptr = ptr::null_mut();
    buf.len = 0;
    buf.cap = 0;
    out
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_clear(b: *mut DmStringBuf) {
    let buf = &mut *b;
    buf.len = 0;
    if !buf.ptr.is_null() {
        *buf.ptr = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_drop(b: *mut DmStringBuf) {
    let buf = &mut *b;
    if !buf.ptr.is_null() {
        let hdr = (buf.ptr as *mut DmHeapStrHeader).sub(1);
        free(hdr as *mut c_void);
        buf.ptr = ptr::null_mut();
        buf.len = 0;
        buf.cap = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_strbuf_len(b: *const DmStringBuf) -> usize {
    (*b).len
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

#[no_mangle]
pub unsafe extern "C" fn dm_rt_strbuf_new(out: *mut DmStringBuf) {
    *out = dm_strbuf_new();
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_strbuf_with_capacity(out: *mut DmStringBuf, cap: usize) {
    *out = dm_strbuf_with_capacity(cap);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_strbuf_push_str(b: *mut DmStringBuf, s: *const DmStr) {
    dm_strbuf_push_str(b, *s);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_strbuf_push_byte(b: *mut DmStringBuf, byte: u8) {
    let len = (*b).len;
    if len >= (*b).cap {
        dm_strbuf_grow(b, 1);
    }
    let buf = &mut *b;
    *buf.ptr.add(len) = byte;
    buf.len = len + 1;
    *buf.ptr.add(len + 1) = 0;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_strbuf_as_str(out: *mut DmStr, b: *const DmStringBuf) {
    *out = dm_strbuf_as_str(b);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_strbuf_freeze(out: *mut DmString, b: *mut DmStringBuf) {
    *out = dm_strbuf_freeze(b);
}
