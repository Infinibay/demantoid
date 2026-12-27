//! Core memory allocation, overflow-checked sizing, generational pool (`DmPool`),
//! and scoped bump arena (`DmRegion`).

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicU32, Ordering};

use crate::alloc::{dme_alloc, dme_free, dme_realloc, AllocHint};
use crate::string::{dm_str_write_ptr_len, DmStr, DmString, DM_TAG_REGION};

// Retained solely for C FFI interop (`crate::ffi`), never used for Demantoid objects.
extern "C" {
    pub(crate) fn calloc(nmemb: usize, size: usize) -> *mut c_void;
    pub(crate) fn free(ptr: *mut c_void);
}

#[inline(never)]
#[cold]
pub(crate) fn dm_oom_abort(what: &str) -> ! {
    crate::io::raw_write_stderr_str("demantoid: allocation overflow or out of memory in ");
    crate::io::raw_write_stderr_str(what);
    crate::io::raw_write_stderr_str("\n");
    crate::io::raw_abort();
}

#[inline(never)]
#[cold]
pub(crate) fn dm_str_oob_abort(idx: usize, len: usize) -> ! {
    crate::io::raw_write_stderr_str("index out of bounds: byte index ");
    crate::io::raw_write_u64(2, idx as u64);
    crate::io::raw_write_stderr_str(" is outside 0...");
    crate::io::raw_write_u64(2, len as u64);
    crate::io::raw_write_stderr_str("\n");
    crate::io::raw_exit(101);
}

#[inline(never)]
#[cold]
pub(crate) fn dm_array_oob_abort(idx: usize, len: usize) -> ! {
    crate::io::raw_write_stderr_str("index out of bounds: array index ");
    crate::io::raw_write_u64(2, idx as u64);
    crate::io::raw_write_stderr_str(" is outside 0...");
    crate::io::raw_write_u64(2, len as u64);
    crate::io::raw_write_stderr_str("\n");
    crate::io::raw_exit(101);
}

#[no_mangle]
#[inline(never)]
#[cold]
pub extern "C" fn dm_rt_array_oob_abort(idx: usize, len: usize) -> ! {
    dm_array_oob_abort(idx, len)
}

#[inline]
pub(crate) fn dm_checked_add_size(a: usize, b: usize, what: &str) -> usize {
    match a.checked_add(b) {
        Some(v) => v,
        None => dm_oom_abort(what),
    }
}

#[inline]
pub(crate) fn dm_checked_mul_size(a: usize, b: usize, what: &str) -> usize {
    match a.checked_mul(b) {
        Some(v) => v,
        None => dm_oom_abort(what),
    }
}

#[inline]
pub(crate) fn dm_grow_cap(cur: usize, min_cap: usize, floor_cap: usize, what: &str) -> usize {
    let base = if cur < floor_cap { floor_cap } else { cur };
    if base >= min_cap {
        return base;
    }
    // O(1) geometric growth: double `cur` when sufficient, otherwise round `min_cap` up to power of 2.
    let doubled = base.saturating_mul(2);
    let target = if doubled >= min_cap {
        doubled
    } else {
        min_cap.checked_next_power_of_two().unwrap_or(min_cap)
    };
    if target < min_cap {
        dm_oom_abort(what);
    }
    target
}

// ==================== Owned Heap Box (`Box[T]` / `indirect`) ====================

/// Allocate a heap box for `Box[T]` / `indirect` payloads via DME.
#[no_mangle]
pub extern "C" fn dm_rt_box_alloc(size: usize) -> *mut c_void {
    let sz = if size != 0 { size } else { 1 };
    // SAFETY: `sz >= 1` is non-zero; `dme_alloc` returns a properly aligned allocation or null on OOM.
    let p = unsafe { dme_alloc(sz, AllocHint::General) };
    if p.is_null() {
        dm_oom_abort("dm_rt_box_alloc");
    }
    p as *mut c_void
}

/// Free a heap box previously allocated by `dm_rt_box_alloc`.
///
/// # Safety
/// `ptr` must be null or a valid pointer returned by `dm_rt_box_alloc` that has not yet been freed.
#[no_mangle]
pub unsafe extern "C" fn dm_rt_box_free(ptr: *mut c_void) {
    if !ptr.is_null() {
        dme_free(ptr as *mut u8);
    }
}

// ==================== DmPool & DmHandle (Generational Arena) ====================

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DmHandle {
    pub idx: u32,
    pub gen: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DmPool {
    /// Each slot: `[u32 gen][u8 alive][3B pad][elem_size bytes]` padded to 8B.
    pub slots: *mut u8,
    pub slot_stride: usize,
    pub elem_size: usize,
    pub len: usize,
    pub cap: usize,
}

const DM_POOL_HEADER_SIZE: usize = 16;
const DM_POOL_BUF_HEADER_SIZE: usize = 16;
const DM_POOL_FREE_NONE: u32 = u32::MAX;
const DM_HANDLE_GEN_BITS: u32 = 20;
const DM_HANDLE_GEN_MASK: u32 = (1 << DM_HANDLE_GEN_BITS) - 1;
const DM_HANDLE_POOL_MASK: u32 = 0xFFF;

static NEXT_POOL_ID: AtomicU32 = AtomicU32::new(1);

fn alloc_pool_id() -> u32 {
    loop {
        let id = NEXT_POOL_ID.fetch_add(1, Ordering::Relaxed) & DM_HANDLE_POOL_MASK;
        if id != 0 {
            return id;
        }
    }
}

#[inline]
fn pack_handle_gen(pool_id: u32, gen_20: u32) -> u32 {
    ((pool_id & DM_HANDLE_POOL_MASK) << DM_HANDLE_GEN_BITS) | (gen_20 & DM_HANDLE_GEN_MASK)
}

/// 16-byte header stored at the start of `DmPool::slots` for O(1) intrusive free-list + bump + pool_id.
#[repr(C)]
struct DmPoolBufHeader {
    free_head: u32,
    high_water: u32,
    pool_id: u32,
    _pad: u32,
}

#[inline]
unsafe fn dm_pool_slot_ptr(pool: &DmPool, idx: usize) -> *mut u8 {
    pool.slots
        .add(DM_POOL_BUF_HEADER_SIZE + idx * pool.slot_stride)
}

#[inline(never)]
#[cold]
fn dm_pool_invalid_abort(h: DmHandle) -> ! {
    crate::io::raw_write_stderr_str("demantoid: stale or invalid Handle(idx=");
    crate::io::raw_write_u64(2, h.idx as u64);
    crate::io::raw_write_stderr_str(", gen=");
    crate::io::raw_write_u64(2, (h.gen & DM_HANDLE_GEN_MASK) as u64);
    crate::io::raw_write_stderr_str(", pool=");
    crate::io::raw_write_u64(2, (h.gen >> DM_HANDLE_GEN_BITS) as u64);
    crate::io::raw_write_stderr_str(")\n");
    crate::io::raw_abort();
}

#[no_mangle]
pub extern "C" fn dm_pool_new(elem_size: usize) -> DmPool {
    let es = if elem_size != 0 { elem_size } else { 1 };
    let raw = dm_checked_add_size(DM_POOL_HEADER_SIZE, es, "dm_pool_new");
    let slot_stride = dm_checked_add_size(raw, 15, "dm_pool_new") & !15usize;
    DmPool {
        slots: ptr::null_mut(),
        slot_stride,
        elem_size: es,
        len: 0,
        cap: 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_pool_insert(p: *mut DmPool, elem: *const c_void) -> DmHandle {
    let pool = &mut *p;
    if !pool.slots.is_null() {
        let hdr = &mut *(pool.slots as *mut DmPoolBufHeader);
        let pool_id = hdr.pool_id;
        // 1. O(1) reuse from intrusive free-list.
        if hdr.free_head != DM_POOL_FREE_NONE {
            let idx = hdr.free_head;
            let slot = dm_pool_slot_ptr(pool, idx as usize);
            hdr.free_head = ptr::read_unaligned(slot.add(8) as *const u32);
            let raw = ptr::read_unaligned(slot as *const u32);
            let mut gen20 = raw & DM_HANDLE_GEN_MASK;
            if gen20 == 0 {
                gen20 = 1;
            }
            let packed = pack_handle_gen(pool_id, gen20);
            ptr::write_unaligned(slot as *mut u32, packed);
            *slot.add(4) = 1;
            ptr::copy_nonoverlapping(
                elem as *const u8,
                slot.add(DM_POOL_HEADER_SIZE),
                pool.elem_size,
            );
            pool.len += 1;
            return DmHandle { idx, gen: packed };
        }
        // 2. O(1) bump from never-used capacity.
        if (hdr.high_water as usize) < pool.cap {
            let idx = hdr.high_water;
            hdr.high_water = idx + 1;
            let slot = dm_pool_slot_ptr(pool, idx as usize);
            let packed = pack_handle_gen(pool_id, 1);
            ptr::write_unaligned(slot as *mut u32, packed);
            *slot.add(4) = 1;
            ptr::copy_nonoverlapping(
                elem as *const u8,
                slot.add(DM_POOL_HEADER_SIZE),
                pool.elem_size,
            );
            pool.len += 1;
            return DmHandle { idx, gen: packed };
        }
    }

    // 3. Grow backing buffer via DME Pool tier.
    let old_cap = pool.cap;
    if old_cap >= (u32::MAX as usize) - 1 {
        dm_oom_abort("dm_pool_insert");
    }
    let mut new_cap = dm_grow_cap(old_cap, old_cap + 1, 16, "dm_pool_insert");
    if new_cap > (u32::MAX as usize) - 1 {
        new_cap = (u32::MAX as usize) - 1;
    }
    let slots_bytes = dm_checked_mul_size(new_cap, pool.slot_stride, "dm_pool_insert");
    let total_bytes = dm_checked_add_size(DM_POOL_BUF_HEADER_SIZE, slots_bytes, "dm_pool_insert");
    let nslots = dme_realloc(pool.slots, total_bytes, AllocHint::Pool);
    if nslots.is_null() {
        dm_oom_abort("dm_pool_insert");
    }
    pool.slots = nslots;
    if old_cap == 0 {
        ptr::write(
            pool.slots as *mut DmPoolBufHeader,
            DmPoolBufHeader {
                free_head: DM_POOL_FREE_NONE,
                high_water: 0,
                pool_id: alloc_pool_id(),
                _pad: 0,
            },
        );
    }
    pool.cap = new_cap;

    let hdr = &mut *(pool.slots as *mut DmPoolBufHeader);
    let pool_id = hdr.pool_id;
    let idx = hdr.high_water;
    hdr.high_water = idx + 1;
    let slot = dm_pool_slot_ptr(pool, idx as usize);
    let packed = pack_handle_gen(pool_id, 1);
    ptr::write_unaligned(slot as *mut u32, packed);
    *slot.add(4) = 1;
    ptr::copy_nonoverlapping(
        elem as *const u8,
        slot.add(DM_POOL_HEADER_SIZE),
        pool.elem_size,
    );
    pool.len += 1;
    DmHandle { idx, gen: packed }
}

#[no_mangle]
pub unsafe extern "C" fn dm_pool_contains(p: *const DmPool, h: DmHandle) -> bool {
    let pool = &*p;
    if pool.slots.is_null() || h.gen == 0 {
        return false;
    }
    let hdr = &*(pool.slots as *const DmPoolBufHeader);
    if h.idx >= hdr.high_water {
        return false;
    }
    let slot = dm_pool_slot_ptr(pool, h.idx as usize);
    if *slot.add(4) == 0 {
        return false;
    }
    let gen = ptr::read_unaligned(slot as *const u32);
    gen == h.gen
}

#[no_mangle]
pub unsafe extern "C" fn dm_pool_get_ptr(p: *const DmPool, h: DmHandle) -> *mut c_void {
    let pool = &*p;
    if pool.slots.is_null() || h.gen == 0 {
        dm_pool_invalid_abort(h);
    }
    let hdr = &*(pool.slots as *const DmPoolBufHeader);
    if h.idx >= hdr.high_water {
        dm_pool_invalid_abort(h);
    }
    let slot = dm_pool_slot_ptr(pool, h.idx as usize);
    if *slot.add(4) == 0 || ptr::read_unaligned(slot as *const u32) != h.gen {
        dm_pool_invalid_abort(h);
    }
    slot.add(DM_POOL_HEADER_SIZE) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_pool_remove(p: *mut DmPool, h: DmHandle) -> bool {
    if !dm_pool_contains(p, h) {
        return false;
    }
    let pool = &mut *p;
    let hdr = &mut *(pool.slots as *mut DmPoolBufHeader);
    let slot = dm_pool_slot_ptr(pool, h.idx as usize);
    let raw = ptr::read_unaligned(slot as *const u32);
    let mut gen20 = (raw & DM_HANDLE_GEN_MASK).wrapping_add(1) & DM_HANDLE_GEN_MASK;
    if gen20 == 0 {
        gen20 = 1;
    }
    ptr::write_unaligned(slot as *mut u32, pack_handle_gen(hdr.pool_id, gen20));
    *slot.add(4) = 0;
    ptr::write_unaligned(slot.add(8) as *mut u32, hdr.free_head);
    hdr.free_head = h.idx;
    pool.len -= 1;
    true
}

#[no_mangle]
pub unsafe extern "C" fn dm_pool_len(p: *const DmPool) -> usize {
    (*p).len
}

#[no_mangle]
pub unsafe extern "C" fn dm_pool_free(p: *mut DmPool) {
    let pool = &mut *p;
    dme_free(pool.slots);
    pool.slots = ptr::null_mut();
    pool.len = 0;
    pool.cap = 0;
}

// Pointer-ABI pool shims
#[no_mangle]
pub unsafe extern "C" fn dm_rt_pool_new(out: *mut DmPool, elem_size: usize) {
    *out = dm_pool_new(elem_size);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_pool_insert(
    out: *mut DmHandle,
    p: *mut DmPool,
    elem: *const c_void,
) {
    *out = dm_pool_insert(p, elem);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_pool_contains(p: *const DmPool, h: *const DmHandle) -> bool {
    dm_pool_contains(p, *h)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_pool_get_ptr(p: *const DmPool, h: *const DmHandle) -> *mut c_void {
    dm_pool_get_ptr(p, *h)
}

/// Non-aborting lookup returning a pointer to the element if `h` is live in `p`, else null.
///
/// # Safety
/// `p` and `h` must be valid, non-null pointers.
#[no_mangle]
pub unsafe extern "C" fn dm_rt_pool_try_get_ptr(p: *const DmPool, h: *const DmHandle) -> *mut c_void {
    if !dm_pool_contains(p, *h) {
        return ptr::null_mut();
    }
    let pool = &*p;
    dm_pool_slot_ptr(pool, (*h).idx as usize).add(DM_POOL_HEADER_SIZE) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_pool_remove(p: *mut DmPool, h: *const DmHandle) -> bool {
    dm_pool_remove(p, *h)
}

/// Move the live element at `h` out of `p` into `out_elem`, freeing the slot and bumping gen.
///
/// # Safety
/// `p`, `h`, and `out_elem` must be valid, non-null pointers, with `out_elem` able to hold `pool.elem_size` bytes.
#[no_mangle]
pub unsafe extern "C" fn dm_rt_pool_take(
    p: *mut DmPool,
    h: *const DmHandle,
    out_elem: *mut c_void,
) -> bool {
    let hv = *h;
    if !dm_pool_contains(p, hv) {
        return false;
    }
    let pool = &mut *p;
    let slot = dm_pool_slot_ptr(pool, hv.idx as usize);
    ptr::copy_nonoverlapping(
        slot.add(DM_POOL_HEADER_SIZE),
        out_elem as *mut u8,
        pool.elem_size,
    );
    dm_pool_remove(p, hv)
}

/// Advance `*cursor_idx` to the next live slot in `p`, writing its handle to `out_h` (if non-null)
/// and returning a pointer to the element, or null when exhausted.
///
/// # Safety
/// `p` and `cursor_idx` must be valid, non-null pointers; `out_h` may be null or a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn dm_rt_pool_next_live(
    p: *const DmPool,
    cursor_idx: *mut u32,
    out_h: *mut DmHandle,
) -> *mut c_void {
    let pool = &*p;
    if pool.slots.is_null() {
        return ptr::null_mut();
    }
    let hdr = &*(pool.slots as *const DmPoolBufHeader);
    let mut i = *cursor_idx;
    while i < hdr.high_water {
        let slot = dm_pool_slot_ptr(pool, i as usize);
        if *slot.add(4) != 0 {
            let gen = ptr::read_unaligned(slot as *const u32);
            *cursor_idx = i + 1;
            if !out_h.is_null() {
                *out_h = DmHandle { idx: i, gen };
            }
            return slot.add(DM_POOL_HEADER_SIZE) as *mut c_void;
        }
        i += 1;
    }
    *cursor_idx = hdr.high_water;
    ptr::null_mut()
}

/// Validate two handles `ha`, `hb` in `p` are both live and refer to distinct slots (`ha.idx != hb.idx`).
/// Writes both element pointers to `out_pa`/`out_pb` and returns `true`, else returns `false`.
///
/// # Safety
/// All pointer arguments must be valid, non-null pointers.
#[no_mangle]
pub unsafe extern "C" fn dm_rt_pool_pair_ptrs(
    p: *mut DmPool,
    ha: *const DmHandle,
    hb: *const DmHandle,
    out_pa: *mut *mut c_void,
    out_pb: *mut *mut c_void,
) -> bool {
    let a = *ha;
    let b = *hb;
    if a.idx == b.idx || !dm_pool_contains(p, a) || !dm_pool_contains(p, b) {
        return false;
    }
    let pool = &*p;
    *out_pa = dm_pool_slot_ptr(pool, a.idx as usize).add(DM_POOL_HEADER_SIZE) as *mut c_void;
    *out_pb = dm_pool_slot_ptr(pool, b.idx as usize).add(DM_POOL_HEADER_SIZE) as *mut c_void;
    true
}

// ==================== DmRegion (Scoped Bump Arena) ====================

#[repr(C)]
pub struct DmRegionChunk {
    pub next: *mut DmRegionChunk,
    pub cap: usize,
    pub used: usize,
    pub _pad: usize,
}

#[repr(C)]
pub struct DmRegion {
    pub head: *mut DmRegionChunk,
    pub total_used: usize,
}

#[inline]
unsafe fn dm_region_chunk_data(c: *mut DmRegionChunk) -> *mut u8 {
    (c as *mut u8).add(core::mem::size_of::<DmRegionChunk>())
}

#[inline(never)]
#[cold]
unsafe fn dm_region_chunk_new(cap: usize) -> *mut DmRegionChunk {
    let total = dm_checked_add_size(
        core::mem::size_of::<DmRegionChunk>(),
        cap,
        "dm_region_chunk_new",
    );
    let c = dme_alloc(total, AllocHint::Scratch) as *mut DmRegionChunk;
    if c.is_null() {
        dm_oom_abort("dm_region_chunk_new");
    }
    (*c).next = ptr::null_mut();
    (*c).cap = cap;
    (*c).used = 0;
    (*c)._pad = 0;
    c
}

#[inline]
fn dm_sanitize_align(align: usize) -> usize {
    if align <= 8 {
        return 8;
    }
    if (align & (align - 1)) == 0 {
        return align;
    }
    let mut p = 8usize;
    while p < align {
        if p > usize::MAX / 2 {
            dm_oom_abort("dm_region_alloc");
        }
        p <<= 1;
    }
    p
}

#[no_mangle]
pub unsafe extern "C" fn dm_region_new(initial_cap: usize) -> *mut DmRegion {
    let r = dme_alloc(core::mem::size_of::<DmRegion>(), AllocHint::Scratch) as *mut DmRegion;
    if r.is_null() {
        dm_oom_abort("dm_region_new");
    }
    let cap = if initial_cap < 4096 {
        4096
    } else {
        initial_cap
    };
    (*r).head = dm_region_chunk_new(cap);
    (*r).total_used = 0;
    r
}

#[no_mangle]
pub unsafe extern "C" fn dm_region_alloc(
    r: *mut DmRegion,
    size: usize,
    align: usize,
) -> *mut c_void {
    let region = &mut *r;
    let align = dm_sanitize_align(align);
    let mut c = region.head;
    let data = dm_region_chunk_data(c);
    let (fits, mut aligned) = if align == 8 {
        if (*c).used > usize::MAX - 7 {
            (false, (*c).cap)
        } else {
            (true, ((*c).used + 7) & !7usize)
        }
    } else {
        let cur = (data as usize).wrapping_add((*c).used);
        if cur > usize::MAX - (align - 1) {
            (false, (*c).cap)
        } else {
            let aligned_addr = (cur + (align - 1)) & !(align - 1);
            (true, aligned_addr - (data as usize))
        }
    };

    if !fits || aligned > (*c).cap || size > (*c).cap - aligned {
        let min_cap = dm_checked_add_size(size, align, "dm_region_alloc");
        let next_cap = dm_grow_cap((*c).cap, min_cap, 4096, "dm_region_alloc");
        let nc = dm_region_chunk_new(next_cap);
        (*nc).next = c;
        region.head = nc;
        c = nc;
        if align == 8 {
            aligned = 0;
        } else {
            let ndata = dm_region_chunk_data(c) as usize;
            let aligned_addr = dm_checked_add_size(ndata, align - 1, "dm_region_alloc")
                & !(align - 1);
            aligned = aligned_addr - ndata;
        }
    }
    let ptr_out = dm_region_chunk_data(c).add(aligned);
    (*c).used = aligned + size;
    region.total_used = region.total_used.saturating_add(size);
    ptr_out as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_region_alloc_string(r: *mut DmRegion, src: DmStr) -> DmString {
    let alloc_len = dm_checked_add_size(src.len, 1, "dm_region_alloc_string");
    let mem = dm_region_alloc(r, alloc_len, 1) as *mut u8;
    if src.len > 0 {
        if !src.ptr.is_null() {
            ptr::copy_nonoverlapping(src.ptr, mem, src.len);
        } else {
            ptr::write_bytes(mem, 0, src.len);
        }
    }
    *mem.add(src.len) = 0;
    let mut s = DmString::empty();
    dm_str_write_ptr_len(&mut s, mem, src.len, DM_TAG_REGION);
    s
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_region_alloc_string(
    out: *mut DmString,
    r: *mut DmRegion,
    src: *const DmStr,
) {
    *out = dm_region_alloc_string(r, *src);
}

#[no_mangle]
pub unsafe extern "C" fn dm_region_used(r: *const DmRegion) -> usize {
    (*r).total_used
}

#[no_mangle]
pub unsafe extern "C" fn dm_region_free(r: *mut DmRegion) {
    if r.is_null() {
        return;
    }
    let mut c = (*r).head;
    while !c.is_null() {
        let next = (*c).next;
        dme_free(c as *mut u8);
        c = next;
    }
    dme_free(r as *mut u8);
}
