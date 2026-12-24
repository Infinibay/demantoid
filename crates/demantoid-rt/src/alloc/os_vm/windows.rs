//! Windows (NT) virtual memory backend (`VirtualAlloc2`, `DiscardVirtualMemory`, `VirtualFree`).

use core::ffi::c_void;
use core::ptr;

use super::{
    os_page_size, round_up_to, CAP_DISCARD_VIRTUAL_MEM, CAP_VIRTUAL_ALLOC2, TARGET_PAGE_SIZE,
};

const MEM_COMMIT: u32 = 0x0000_1000;
const MEM_RESERVE: u32 = 0x0000_2000;
const MEM_DECOMMIT: u32 = 0x0000_4000;
const MEM_RELEASE: u32 = 0x0000_8000;
const MEM_RESET: u32 = 0x0008_0000;
const PAGE_READWRITE: u32 = 0x04;

#[repr(C)]
struct SystemInfo {
    oem_id: u32,
    page_size: u32,
    min_app_addr: *mut c_void,
    max_app_addr: *mut c_void,
    active_proc_mask: usize,
    num_processors: u32,
    processor_type: u32,
    alloc_granularity: u32,
    processor_level: u16,
    processor_revision: u16,
}

#[repr(C)]
struct MemAddressRequirements {
    lowest_starting_address: *mut c_void,
    highest_ending_address: *mut c_void,
    alignment: usize,
}

#[repr(C)]
struct MemExtendedParameter {
    type_and_reserved: u64,
    pointer: *mut c_void,
}

type VirtualAlloc2Fn = unsafe extern "system" fn(
    process: *mut c_void,
    base_address: *mut c_void,
    size: usize,
    allocation_type: u32,
    page_protection: u32,
    extended_parameters: *mut MemExtendedParameter,
    parameter_count: u32,
) -> *mut c_void;

type DiscardVirtualMemoryFn =
    unsafe extern "system" fn(virtual_address: *mut c_void, size: usize) -> u32;

extern "system" {
    fn VirtualAlloc(
        lp_address: *mut c_void,
        dw_size: usize,
        fl_allocation_type: u32,
        fl_protect: u32,
    ) -> *mut c_void;
    fn VirtualFree(lp_address: *mut c_void, dw_size: usize, dw_free_type: u32) -> i32;
    fn GetSystemInfo(lp_system_info: *mut SystemInfo);
    fn GetModuleHandleA(lp_module_name: *const u8) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *mut c_void;
}

fn resolve_kernelbase_proc(name: &'static [u8]) -> *mut c_void {
    unsafe {
        let h = GetModuleHandleA(b"kernelbase.dll\0".as_ptr());
        if h.is_null() {
            return ptr::null_mut();
        }
        GetProcAddress(h, name.as_ptr())
    }
}

fn resolve_virtual_alloc2() -> Option<VirtualAlloc2Fn> {
    let p = resolve_kernelbase_proc(b"VirtualAlloc2\0");
    if p.is_null() {
        None
    } else {
        // SAFETY: Symbol signature matches Win32 `VirtualAlloc2`.
        Some(unsafe { core::mem::transmute::<*mut c_void, VirtualAlloc2Fn>(p) })
    }
}

fn resolve_discard_virtual_memory() -> Option<DiscardVirtualMemoryFn> {
    let p = resolve_kernelbase_proc(b"DiscardVirtualMemory\0");
    if p.is_null() {
        None
    } else {
        // SAFETY: Symbol signature matches Win32 `DiscardVirtualMemory`.
        Some(unsafe { core::mem::transmute::<*mut c_void, DiscardVirtualMemoryFn>(p) })
    }
}

pub(super) fn detect_page_size() -> usize {
    unsafe {
        let mut si: SystemInfo = core::mem::zeroed();
        GetSystemInfo(&mut si);
        let ps = si.page_size as usize;
        if ps > 0 && ps.is_power_of_two() {
            ps
        } else {
            TARGET_PAGE_SIZE
        }
    }
}

pub(super) fn probe_os_vm_caps() -> u32 {
    let mut caps = 0u32;
    if resolve_virtual_alloc2().is_some() {
        caps |= CAP_VIRTUAL_ALLOC2;
    }
    if resolve_discard_virtual_memory().is_some() {
        caps |= CAP_DISCARD_VIRTUAL_MEM;
    }
    caps
}

pub(super) unsafe fn alloc_aligned_rw(size: usize, align: usize) -> *mut u8 {
    let ps = os_page_size();
    let req_size = round_up_to(size, ps);
    let req_align = align.max(64 * 1024);

    if let Some(va2) = resolve_virtual_alloc2() {
        let mut req = MemAddressRequirements {
            lowest_starting_address: ptr::null_mut(),
            highest_ending_address: ptr::null_mut(),
            alignment: req_align,
        };
        let mut param = MemExtendedParameter {
            type_and_reserved: 1, // MemExtendedParameterAddressRequirements
            pointer: (&mut req as *mut MemAddressRequirements).cast::<c_void>(),
        };
        let p = va2(
            ptr::null_mut(),
            ptr::null_mut(),
            req_size,
            MEM_RESERVE | MEM_COMMIT,
            PAGE_READWRITE,
            &mut param,
            1,
        );
        if !p.is_null() {
            return p as *mut u8;
        }
    }

    let Some(over_size) = req_size.checked_add(req_align) else {
        return ptr::null_mut();
    };
    for _ in 0..32 {
        let probe = VirtualAlloc(ptr::null_mut(), over_size, MEM_RESERVE, PAGE_READWRITE);
        if probe.is_null() {
            return ptr::null_mut();
        }
        let aligned = round_up_to(probe as usize, req_align) as *mut c_void;
        VirtualFree(probe, 0, MEM_RELEASE);
        let p = VirtualAlloc(aligned, req_size, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
        if !p.is_null() {
            return p as *mut u8;
        }
    }
    ptr::null_mut()
}

pub(super) unsafe fn commit(ptr: *mut u8, size: usize) -> bool {
    if ptr.is_null() || size == 0 {
        return true;
    }
    !VirtualAlloc(ptr as *mut c_void, size, MEM_COMMIT, PAGE_READWRITE).is_null()
}

#[allow(dead_code)]
pub(super) unsafe fn populate_write(_ptr: *mut u8, _size: usize) {}

pub(super) unsafe fn decommit_lazy(ptr: *mut u8, size: usize) {
    if ptr.is_null() || size == 0 {
        return;
    }
    if let Some(discard) = resolve_discard_virtual_memory() {
        let _ = discard(ptr as *mut c_void, size);
    } else {
        let _ = VirtualAlloc(ptr as *mut c_void, size, MEM_RESET, PAGE_READWRITE);
    }
}

pub(super) unsafe fn decommit_immediate(ptr: *mut u8, size: usize) {
    if !ptr.is_null() && size > 0 {
        let _ = VirtualFree(ptr as *mut c_void, size, MEM_DECOMMIT);
    }
}

pub(super) unsafe fn release(ptr: *mut u8, _size: usize) {
    if !ptr.is_null() {
        let _ = VirtualFree(ptr as *mut c_void, 0, MEM_RELEASE);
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
