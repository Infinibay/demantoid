//! Generic POSIX fallback virtual memory backend (FreeBSD, OpenBSD, NetBSD, etc.).

use core::ffi::{c_int, c_void};
use core::ptr;

use super::{os_page_size, round_up_to, TARGET_PAGE_SIZE};

const PROT_READ: c_int = 0x1;
const PROT_WRITE: c_int = 0x2;
const MAP_PRIVATE: c_int = 0x02;
const MAP_ANON: c_int = 0x1000;
const MAP_FAILED: *mut c_void = usize::MAX as *mut c_void;

extern "C" {
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
}

pub(super) fn detect_page_size() -> usize {
    TARGET_PAGE_SIZE
}

pub(super) fn probe_os_vm_caps() -> u32 {
    0
}

pub(super) unsafe fn alloc_aligned_rw(size: usize, align: usize) -> *mut u8 {
    let ps = os_page_size();
    let req_size = round_up_to(size, ps);
    let req_align = align.max(ps);
    let Some(over_size) = req_size.checked_add(req_align) else {
        return ptr::null_mut();
    };
    let raw = mmap(
        ptr::null_mut(),
        over_size,
        PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANON,
        -1,
        0,
    );
    if raw == MAP_FAILED || raw.is_null() {
        return ptr::null_mut();
    }
    let raw_addr = raw as usize;
    let aligned_addr = round_up_to(raw_addr, req_align);
    let prefix = aligned_addr - raw_addr;
    let suffix = over_size - prefix - req_size;
    if prefix > 0 {
        munmap(raw, prefix);
    }
    if suffix > 0 {
        munmap((aligned_addr + req_size) as *mut c_void, suffix);
    }
    aligned_addr as *mut u8
}

pub(super) unsafe fn commit(_ptr: *mut u8, _size: usize) -> bool {
    true
}

#[allow(dead_code)]
pub(super) unsafe fn populate_write(_ptr: *mut u8, _size: usize) {}
pub(super) unsafe fn decommit_lazy(_ptr: *mut u8, _size: usize) {}
pub(super) unsafe fn decommit_immediate(_ptr: *mut u8, _size: usize) {}

pub(super) unsafe fn release(ptr: *mut u8, size: usize) {
    if !ptr.is_null() && size > 0 {
        let _ = munmap(ptr as *mut c_void, round_up_to(size, os_page_size()));
    }
}

pub(super) unsafe fn hint_hugepage(_ptr: *mut u8, _size: usize) {}

pub(super) unsafe fn remap_grow(
    _ptr: *mut u8,
    _old_size: usize,
    _new_size: usize,
    _req_align: usize,
) -> *mut u8 {
    ptr::null_mut()
}
