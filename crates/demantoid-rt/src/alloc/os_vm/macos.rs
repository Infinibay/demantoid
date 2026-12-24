//! macOS (XNU / Mach) virtual memory backend (`mmap`, `VM_MAKE_TAG`, `MADV_FREE_REUSABLE`/`REUSE`).

use core::ffi::{c_int, c_long, c_void};
use core::ptr;

use super::{
    os_page_size, round_up_to, CAP_MADV_FREE, CAP_MADV_FREE_REUSABLE, TARGET_PAGE_SIZE,
};

const PROT_READ: c_int = 0x1;
const PROT_WRITE: c_int = 0x2;
const MAP_PRIVATE: c_int = 0x0002;
const MAP_ANON: c_int = 0x1000;
const MAP_FAILED: *mut c_void = usize::MAX as *mut c_void;

const MADV_WILLNEED: c_int = 3;
const MADV_FREE: c_int = 5;
const MADV_FREE_REUSABLE: c_int = 7;
const MADV_FREE_REUSE: c_int = 8;

// Application VM tag for Xcode Instruments / `vmmap` (user-defined range 240..255).
const VM_TAG_DEMANTOID: c_int = 242 << 24;
const _SC_PAGESIZE: c_int = 29;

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
    fn madvise(addr: *mut c_void, len: usize, advice: c_int) -> c_int;
    fn sysconf(name: c_int) -> c_long;
}

pub(super) fn detect_page_size() -> usize {
    // SAFETY: `sysconf(_SC_PAGESIZE)` is a read-only POSIX query.
    let v = unsafe { sysconf(_SC_PAGESIZE) };
    if v > 0 && (v as usize).is_power_of_two() {
        v as usize
    } else {
        TARGET_PAGE_SIZE
    }
}

pub(super) fn probe_os_vm_caps() -> u32 {
    CAP_MADV_FREE | CAP_MADV_FREE_REUSABLE
}

pub(super) unsafe fn alloc_aligned_rw(size: usize, align: usize) -> *mut u8 {
    let ps = os_page_size();
    let req_size = round_up_to(size, ps);
    let req_align = align.max(ps);

    if req_align <= ps {
        let p = mmap(
            ptr::null_mut(),
            req_size,
            PROT_READ | PROT_WRITE,
            MAP_PRIVATE | MAP_ANON,
            VM_TAG_DEMANTOID,
            0,
        );
        return if p == MAP_FAILED {
            ptr::null_mut()
        } else {
            p as *mut u8
        };
    }

    let Some(over_size) = req_size.checked_add(req_align) else {
        return ptr::null_mut();
    };
    let raw = mmap(
        ptr::null_mut(),
        over_size,
        PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANON,
        VM_TAG_DEMANTOID,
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

pub(super) unsafe fn commit(ptr: *mut u8, size: usize) -> bool {
    if ptr.is_null() || size == 0 {
        return true;
    }
    let _ = madvise(ptr as *mut c_void, size, MADV_FREE_REUSE);
    true
}

#[allow(dead_code)]
pub(super) unsafe fn populate_write(ptr: *mut u8, size: usize) {
    if !ptr.is_null() && size > 0 {
        let _ = madvise(ptr as *mut c_void, size, MADV_WILLNEED);
    }
}

pub(super) unsafe fn decommit_lazy(ptr: *mut u8, size: usize) {
    if ptr.is_null() || size == 0 {
        return;
    }
    if madvise(ptr as *mut c_void, size, MADV_FREE_REUSABLE) != 0 {
        let _ = madvise(ptr as *mut c_void, size, MADV_FREE);
    }
}

pub(super) unsafe fn decommit_immediate(ptr: *mut u8, size: usize) {
    decommit_lazy(ptr, size);
}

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
