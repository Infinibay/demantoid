//! Linux virtual memory backend (`mmap`, `mremap`, `madvise` with runtime probing).

use core::ffi::{c_int, c_long, c_void};
use core::ptr;

use super::{
    os_page_size, os_vm_caps, round_up_to, CAP_MADV_DONTNEED, CAP_MADV_FREE, CAP_MADV_HUGEPAGE,
    CAP_MADV_POPULATE_WRITE, CAP_MREMAP, TARGET_PAGE_SIZE,
};

const PROT_READ: c_int = 0x1;
const PROT_WRITE: c_int = 0x2;
const MAP_PRIVATE: c_int = 0x02;
const MAP_ANONYMOUS: c_int = 0x20;
const MAP_FAILED: *mut c_void = usize::MAX as *mut c_void;

const MADV_WILLNEED: c_int = 3;
const MADV_DONTNEED: c_int = 4;
const MADV_FREE: c_int = 8;
const MADV_HUGEPAGE: c_int = 14;
const MADV_POPULATE_WRITE: c_int = 23;

const MREMAP_MAYMOVE: c_int = 1;
const MREMAP_FIXED: c_int = 2;
const _SC_PAGESIZE: c_int = 30;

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
    fn mremap(
        old_address: *mut c_void,
        old_size: usize,
        new_size: usize,
        flags: c_int,
        ...
    ) -> *mut c_void;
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
    let mut caps = CAP_MREMAP | CAP_MADV_DONTNEED | CAP_MADV_HUGEPAGE;
    let ps = os_page_size();
    // SAFETY: Temporary 1-page anonymous mapping, unmapped before returning.
    unsafe {
        let p = mmap(
            ptr::null_mut(),
            ps,
            PROT_READ | PROT_WRITE,
            MAP_PRIVATE | MAP_ANONYMOUS,
            -1,
            0,
        );
        if p != MAP_FAILED && !p.is_null() {
            if madvise(p, ps, MADV_FREE) == 0 {
                caps |= CAP_MADV_FREE;
            }
            if madvise(p, ps, MADV_POPULATE_WRITE) == 0 {
                caps |= CAP_MADV_POPULATE_WRITE;
            }
            munmap(p, ps);
        }
    }
    caps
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
            MAP_PRIVATE | MAP_ANONYMOUS,
            -1,
            0,
        );
        return if p == MAP_FAILED {
            ptr::null_mut()
        } else {
            p as *mut u8
        };
    }

    // Fast optimistic attempt: Linux frequently returns 2 MiB-aligned addresses directly.
    let direct = mmap(
        ptr::null_mut(),
        req_size,
        PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANONYMOUS,
        -1,
        0,
    );
    if direct != MAP_FAILED && !direct.is_null() {
        if (direct as usize) & (req_align - 1) == 0 {
            return direct as *mut u8;
        }
        munmap(direct, req_size);
    }

    // Guaranteed alignment: over-reserve `req_size + req_align`, then trim prefix & suffix.
    let Some(over_size) = req_size.checked_add(req_align) else {
        return ptr::null_mut();
    };
    let raw = mmap(
        ptr::null_mut(),
        over_size,
        PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANONYMOUS,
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
    // Linux anonymous mappings re-fault zero pages automatically after MADV_DONTNEED/MADV_FREE.
    true
}

#[allow(dead_code)]
pub(super) unsafe fn populate_write(ptr: *mut u8, size: usize) {
    if ptr.is_null() || size == 0 {
        return;
    }
    if (os_vm_caps() & CAP_MADV_POPULATE_WRITE) != 0 {
        let _ = madvise(ptr as *mut c_void, size, MADV_POPULATE_WRITE);
    } else {
        let _ = madvise(ptr as *mut c_void, size, MADV_WILLNEED);
    }
}

pub(super) unsafe fn decommit_lazy(ptr: *mut u8, size: usize) {
    if ptr.is_null() || size == 0 {
        return;
    }
    if (os_vm_caps() & CAP_MADV_FREE) != 0 {
        let _ = madvise(ptr as *mut c_void, size, MADV_FREE);
    } else {
        let _ = madvise(ptr as *mut c_void, size, MADV_DONTNEED);
    }
}

pub(super) unsafe fn decommit_immediate(ptr: *mut u8, size: usize) {
    if ptr.is_null() || size == 0 {
        return;
    }
    let _ = madvise(ptr as *mut c_void, size, MADV_DONTNEED);
}

pub(super) unsafe fn release(ptr: *mut u8, size: usize) {
    if ptr.is_null() || size == 0 {
        return;
    }
    let _ = munmap(ptr as *mut c_void, round_up_to(size, os_page_size()));
}

pub(super) unsafe fn hint_hugepage(ptr: *mut u8, size: usize) {
    if ptr.is_null() || size < 2 * 1024 * 1024 {
        return;
    }
    let _ = madvise(ptr as *mut c_void, size, MADV_HUGEPAGE);
}

/// Zero-copy kernel page-table grow via `mremap` preserving `req_align`.
///
/// Guarantees OOM safety for C `realloc`: on failure returns `null_mut()` and leaves the
/// original mapping at `ptr` completely intact (never aborts).
pub(super) unsafe fn remap_grow(
    ptr: *mut u8,
    old_size: usize,
    new_size: usize,
    req_align: usize,
) -> *mut u8 {
    if ptr.is_null() || new_size <= old_size {
        return ptr::null_mut();
    }
    let ps = os_page_size();
    let old_sz = round_up_to(old_size, ps);
    let new_sz = round_up_to(new_size, ps);
    if new_sz < new_size {
        return ptr::null_mut();
    }

    // 1. Try zero-copy in-place growth first (`flags = 0`): `ptr` is already `req_align`-aligned.
    let in_place = mremap(ptr as *mut c_void, old_sz, new_sz, 0);
    if in_place != MAP_FAILED && !in_place.is_null() {
        return in_place as *mut u8;
    }

    // 2. Pre-reserve a `req_align`-aligned destination, then atomically remap with `MREMAP_FIXED`.
    //    If reservation or `mremap` fails on OOM, the original mapping at `ptr` remains intact.
    let aligned = alloc_aligned_rw(new_sz, req_align);
    if aligned.is_null() {
        return ptr::null_mut();
    }
    let res = mremap(
        ptr as *mut c_void,
        old_sz,
        new_sz,
        MREMAP_MAYMOVE | MREMAP_FIXED,
        aligned as *mut c_void,
    );
    if res == MAP_FAILED || res.is_null() {
        munmap(aligned as *mut c_void, new_sz);
        return ptr::null_mut();
    }
    res as *mut u8
}
