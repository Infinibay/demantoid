//! Vendor-neutral GPU Hardware Abstraction Layer (HAL) and OCP FP8 / FP4 codecs.
//!
//! Dynamically loads the host GPU driver at runtime via `dlopen` (zero compile-time
//! SDK dependencies on `nvcc`, `hipcc`, or `icpx`):
//! - NVIDIA CUDA Driver API (`libcuda.so.1` / `libcuda.so`) — runs LLVM `nvptx64` PTX
//! - AMD ROCm HIP Driver API (`libamdhip64.so`) — runs LLVM `amdgcn` HSACO
//! - Intel Level Zero API (`libze_loader.so.1`) — runs LLVM `spirv64` SPIR-V
//! - Automatic CPU fallback when no hardware GPU is present (guarantees 100% portability)

use core::ffi::{c_char, c_int, c_uint, c_void};
use core::ptr;
use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::collections::HashMap;
use std::ffi::CString;
use std::sync::{Mutex, OnceLock};

use crate::string::{dm_string_from_bytes, DmStr, DmString};

// Canonical vendor-neutral GPU capability bitmask (must match `demantoid_ast::gpu_capability_bit`).
pub const GPU_CAP_F16: u64 = 1 << 0;
pub const GPU_CAP_BF16: u64 = 1 << 1;
pub const GPU_CAP_FP8: u64 = 1 << 2;
pub const GPU_CAP_FP4: u64 = 1 << 3;
pub const GPU_CAP_F64: u64 = 1 << 4;
pub const GPU_CAP_MATRIX_F16: u64 = 1 << 5;
pub const GPU_CAP_MATRIX_BF16: u64 = 1 << 6;
pub const GPU_CAP_MATRIX_FP8: u64 = 1 << 7;
pub const GPU_CAP_MATRIX_FP4: u64 = 1 << 8;
pub const GPU_CAP_SUBGROUP_SHUFFLE: u64 = 1 << 9;
pub const GPU_CAP_ASYNC_COPY: u64 = 1 << 10;
pub const GPU_CAP_GRAPH_CAPTURE: u64 = 1 << 11;
pub const GPU_CAP_HARDWARE_GPU: u64 = 1 << 12;
pub const GPU_CAP_SHARED_MEM: u64 = 1 << 13;
pub const GPU_CAP_ATOMICS_F32: u64 = 1 << 14;

pub const GPU_BACKEND_CPU: i64 = 0;
pub const GPU_BACKEND_CUDA: i64 = 1;
pub const GPU_BACKEND_ROCM: i64 = 2;
pub const GPU_BACKEND_LEVEL_ZERO: i64 = 3;

#[cfg(unix)]
extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

#[cfg(unix)]
const RTLD_LAZY: c_int = 1;

#[cfg(unix)]
unsafe fn try_dlopen(names: &[&str]) -> *mut c_void {
    for &name in names {
        if let Ok(c) = CString::new(name) {
            let h = dlopen(c.as_ptr(), RTLD_LAZY);
            if !h.is_null() {
                return h;
            }
        }
    }
    ptr::null_mut()
}

#[cfg(unix)]
unsafe fn load_sym<T>(lib: *mut c_void, name: &str) -> Option<T> {
    let c = CString::new(name).ok()?;
    let p = dlsym(lib, c.as_ptr());
    if p.is_null() {
        None
    } else {
        Some(core::mem::transmute_copy(&p))
    }
}

// ==================== NVIDIA CUDA Driver API Table ====================
type CuResult = c_int;
type CuDevice = c_int;
type CuDevicePtr = u64;

#[allow(dead_code)]
struct CudaApi {
    _lib: *mut c_void,
    ctx: *mut c_void,
    cu_mem_alloc: unsafe extern "C" fn(*mut CuDevicePtr, usize) -> CuResult,
    cu_mem_free: unsafe extern "C" fn(CuDevicePtr) -> CuResult,
    cu_memcpy_h2d: unsafe extern "C" fn(CuDevicePtr, *const c_void, usize) -> CuResult,
    cu_memcpy_d2h: unsafe extern "C" fn(*mut c_void, CuDevicePtr, usize) -> CuResult,
    cu_memcpy_d2d: unsafe extern "C" fn(CuDevicePtr, CuDevicePtr, usize) -> CuResult,
    cu_memset_d8: unsafe extern "C" fn(CuDevicePtr, u8, usize) -> CuResult,
    cu_module_load_data: unsafe extern "C" fn(*mut *mut c_void, *const c_void) -> CuResult,
    cu_module_get_function:
        unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *const c_char) -> CuResult,
    cu_launch_kernel: unsafe extern "C" fn(
        *mut c_void,
        c_uint,
        c_uint,
        c_uint,
        c_uint,
        c_uint,
        c_uint,
        c_uint,
        *mut c_void,
        *mut *mut c_void,
        *mut *mut c_void,
    ) -> CuResult,
    cu_ctx_synchronize: unsafe extern "C" fn() -> CuResult,
    cu_ctx_set_current: unsafe extern "C" fn(*mut c_void) -> CuResult,
}

unsafe impl Send for CudaApi {}
unsafe impl Sync for CudaApi {}

// ==================== AMD ROCm HIP Driver API Table ====================
type HipError = c_int;

#[allow(dead_code)]
struct RocmApi {
    _lib: *mut c_void,
    hip_malloc: unsafe extern "C" fn(*mut *mut c_void, usize) -> HipError,
    hip_free: unsafe extern "C" fn(*mut c_void) -> HipError,
    hip_memcpy: unsafe extern "C" fn(*mut c_void, *const c_void, usize, c_int) -> HipError,
    hip_memset: unsafe extern "C" fn(*mut c_void, c_int, usize) -> HipError,
    hip_device_synchronize: unsafe extern "C" fn() -> HipError,
    hip_module_load_data: unsafe extern "C" fn(*mut *mut c_void, *const c_void) -> HipError,
    hip_module_get_function:
        unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *const c_char) -> HipError,
    hip_module_launch_kernel: unsafe extern "C" fn(
        *mut c_void,
        c_uint,
        c_uint,
        c_uint,
        c_uint,
        c_uint,
        c_uint,
        c_uint,
        *mut c_void,
        *mut *mut c_void,
        *mut *mut c_void,
    ) -> HipError,
}

unsafe impl Send for RocmApi {}
unsafe impl Sync for RocmApi {}

// ==================== Intel Level Zero API Table ====================
type ZeResult = c_int;

#[repr(C)]
struct ZeContextDesc {
    stype: u32,
    pnext: *const c_void,
    flags: u32,
}

#[repr(C)]
struct ZeCommandQueueDesc {
    stype: u32,
    pnext: *const c_void,
    ordinal: u32,
    index: u32,
    flags: u32,
    mode: u32,
    priority: u32,
}

#[repr(C)]
struct ZeDeviceMemAllocDesc {
    stype: u32,
    pnext: *const c_void,
    flags: u32,
    ordinal: u32,
}

#[repr(C)]
struct ZeModuleDesc {
    stype: u32,
    pnext: *const c_void,
    format: u32,
    input_size: usize,
    p_input_module: *const u8,
    p_build_flags: *const c_char,
    p_constants: *const c_void,
}

#[repr(C)]
struct ZeKernelDesc {
    stype: u32,
    pnext: *const c_void,
    flags: u32,
    p_kernel_name: *const c_char,
}

#[repr(C)]
struct ZeGroupCount {
    group_count_x: u32,
    group_count_y: u32,
    group_count_z: u32,
}

#[allow(dead_code)]
struct LevelZeroApi {
    _lib: *mut c_void,
    context: *mut c_void,
    device: *mut c_void,
    cmd_list: *mut c_void,
    ze_mem_alloc_device: unsafe extern "C" fn(
        *mut c_void,
        *const ZeDeviceMemAllocDesc,
        usize,
        usize,
        *mut c_void,
        *mut *mut c_void,
    ) -> ZeResult,
    ze_mem_free: unsafe extern "C" fn(*mut c_void, *mut c_void) -> ZeResult,
    ze_cmd_append_copy: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        *const c_void,
        usize,
        *mut c_void,
        u32,
        *mut *mut c_void,
    ) -> ZeResult,
    ze_cmd_append_fill: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        *const c_void,
        usize,
        usize,
        *mut c_void,
        u32,
        *mut *mut c_void,
    ) -> ZeResult,
    ze_cmd_host_sync: unsafe extern "C" fn(*mut c_void, u64) -> ZeResult,
    ze_module_create: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        *const ZeModuleDesc,
        *mut *mut c_void,
        *mut *mut c_void,
    ) -> ZeResult,
    ze_kernel_create:
        unsafe extern "C" fn(*mut c_void, *const ZeKernelDesc, *mut *mut c_void) -> ZeResult,
    ze_kernel_set_arg: unsafe extern "C" fn(*mut c_void, u32, usize, *const c_void) -> ZeResult,
    ze_kernel_set_group_size: unsafe extern "C" fn(*mut c_void, u32, u32, u32) -> ZeResult,
    ze_cmd_append_launch: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        *const ZeGroupCount,
        *mut c_void,
        u32,
        *mut *mut c_void,
    ) -> ZeResult,
}

unsafe impl Send for LevelZeroApi {}
unsafe impl Sync for LevelZeroApi {}

enum Backend {
    Cuda(CudaApi),
    Rocm(RocmApi),
    LevelZero(LevelZeroApi),
    CpuFallback,
}

struct CachedKernel {
    _module: usize,
    func: usize,
}

struct GpuState {
    backend: Backend,
    backend_kind: i64,
    backend_name: String,
    device_name: String,
    device_count: i64,
    vram_bytes: u64,
    subgroup_size: i64,
    capabilities: u64,
    kernels: Mutex<HashMap<String, CachedKernel>>,
    cpu_allocs: Mutex<HashMap<usize, usize>>,
}

static GPU_STATE: OnceLock<GpuState> = OnceLock::new();

#[cfg(unix)]
unsafe fn try_init_cuda() -> Option<GpuState> {
    let lib = try_dlopen(&["libcuda.so.1", "libcuda.so"]);
    if lib.is_null() {
        return None;
    }
    let cu_init: unsafe extern "C" fn(c_uint) -> CuResult = load_sym(lib, "cuInit")?;
    let cu_device_get_count: unsafe extern "C" fn(*mut c_int) -> CuResult =
        load_sym(lib, "cuDeviceGetCount")?;
    let cu_device_get: unsafe extern "C" fn(*mut CuDevice, c_int) -> CuResult =
        load_sym(lib, "cuDeviceGet")?;
    let cu_device_get_name: unsafe extern "C" fn(*mut c_char, c_int, CuDevice) -> CuResult =
        load_sym(lib, "cuDeviceGetName")?;
    let cu_device_total_mem: unsafe extern "C" fn(*mut usize, CuDevice) -> CuResult =
        load_sym(lib, "cuDeviceTotalMem_v2").or_else(|| load_sym(lib, "cuDeviceTotalMem"))?;
    let cu_device_get_attr: unsafe extern "C" fn(*mut c_int, c_int, CuDevice) -> CuResult =
        load_sym(lib, "cuDeviceGetAttribute")?;
    let cu_primary_ctx_retain: unsafe extern "C" fn(*mut *mut c_void, CuDevice) -> CuResult =
        load_sym(lib, "cuDevicePrimaryCtxRetain")?;
    let cu_ctx_set_current: unsafe extern "C" fn(*mut c_void) -> CuResult =
        load_sym(lib, "cuCtxSetCurrent")?;
    let cu_mem_alloc: unsafe extern "C" fn(*mut CuDevicePtr, usize) -> CuResult =
        load_sym(lib, "cuMemAlloc_v2").or_else(|| load_sym(lib, "cuMemAlloc"))?;
    let cu_mem_free: unsafe extern "C" fn(CuDevicePtr) -> CuResult =
        load_sym(lib, "cuMemFree_v2").or_else(|| load_sym(lib, "cuMemFree"))?;
    let cu_memcpy_h2d: unsafe extern "C" fn(CuDevicePtr, *const c_void, usize) -> CuResult =
        load_sym(lib, "cuMemcpyHtoD_v2").or_else(|| load_sym(lib, "cuMemcpyHtoD"))?;
    let cu_memcpy_d2h: unsafe extern "C" fn(*mut c_void, CuDevicePtr, usize) -> CuResult =
        load_sym(lib, "cuMemcpyDtoH_v2").or_else(|| load_sym(lib, "cuMemcpyDtoH"))?;
    let cu_memcpy_d2d: unsafe extern "C" fn(CuDevicePtr, CuDevicePtr, usize) -> CuResult =
        load_sym(lib, "cuMemcpyDtoD_v2").or_else(|| load_sym(lib, "cuMemcpyDtoD"))?;
    let cu_memset_d8: unsafe extern "C" fn(CuDevicePtr, u8, usize) -> CuResult =
        load_sym(lib, "cuMemsetD8_v2").or_else(|| load_sym(lib, "cuMemsetD8"))?;
    let cu_module_load_data: unsafe extern "C" fn(*mut *mut c_void, *const c_void) -> CuResult =
        load_sym(lib, "cuModuleLoadData")?;
    let cu_module_get_function: unsafe extern "C" fn(
        *mut *mut c_void,
        *mut c_void,
        *const c_char,
    ) -> CuResult = load_sym(lib, "cuModuleGetFunction")?;
    let cu_launch_kernel = load_sym(lib, "cuLaunchKernel")?;
    let cu_ctx_synchronize = load_sym(lib, "cuCtxSynchronize")?;

    if cu_init(0) != 0 {
        return None;
    }
    let mut count: c_int = 0;
    if cu_device_get_count(&mut count) != 0 || count <= 0 {
        return None;
    }
    let mut dev: CuDevice = 0;
    if cu_device_get(&mut dev, 0) != 0 {
        return None;
    }
    let mut name_buf = [0u8; 256];
    let device_name = if cu_device_get_name(name_buf.as_mut_ptr() as *mut c_char, 255, dev) == 0 {
        let nul = name_buf.iter().position(|&b| b == 0).unwrap_or(255);
        String::from_utf8_lossy(&name_buf[..nul]).to_string()
    } else {
        "GPU Device 0".to_string()
    };
    let mut vram: usize = 0;
    let _ = cu_device_total_mem(&mut vram, dev);
    let mut major: c_int = 0;
    let mut minor: c_int = 0;
    let _ = cu_device_get_attr(&mut major, 75, dev); // COMPUTE_CAPABILITY_MAJOR
    let _ = cu_device_get_attr(&mut minor, 76, dev); // COMPUTE_CAPABILITY_MINOR
    let sm = major * 10 + minor;

    let mut ctx: *mut c_void = ptr::null_mut();
    if cu_primary_ctx_retain(&mut ctx, dev) != 0 || ctx.is_null() {
        return None;
    }
    let _ = cu_ctx_set_current(ctx);

    let mut caps = GPU_CAP_HARDWARE_GPU
        | GPU_CAP_SHARED_MEM
        | GPU_CAP_SUBGROUP_SHUFFLE
        | GPU_CAP_ATOMICS_F32
        | GPU_CAP_F16
        | GPU_CAP_F64
        | GPU_CAP_GRAPH_CAPTURE;
    if sm >= 70 {
        caps |= GPU_CAP_MATRIX_F16;
    }
    if sm >= 80 {
        caps |= GPU_CAP_BF16 | GPU_CAP_MATRIX_BF16 | GPU_CAP_ASYNC_COPY;
    }
    if sm >= 89 {
        caps |= GPU_CAP_FP8 | GPU_CAP_MATRIX_FP8;
    }
    if sm >= 100 {
        caps |= GPU_CAP_FP4 | GPU_CAP_MATRIX_FP4;
    }

    Some(GpuState {
        backend: Backend::Cuda(CudaApi {
            _lib: lib,
            ctx,
            cu_mem_alloc,
            cu_mem_free,
            cu_memcpy_h2d,
            cu_memcpy_d2h,
            cu_memcpy_d2d,
            cu_memset_d8,
            cu_module_load_data,
            cu_module_get_function,
            cu_launch_kernel,
            cu_ctx_synchronize,
            cu_ctx_set_current,
        }),
        backend_kind: GPU_BACKEND_CUDA,
        backend_name: "cuda-driver".to_string(),
        device_name,
        device_count: count as i64,
        vram_bytes: vram as u64,
        subgroup_size: 32,
        capabilities: caps,
        kernels: Mutex::new(HashMap::new()),
        cpu_allocs: Mutex::new(HashMap::new()),
    })
}

#[cfg(unix)]
unsafe fn try_init_rocm() -> Option<GpuState> {
    let lib = try_dlopen(&[
        "libamdhip64.so",
        "libamdhip64.so.6",
        "libamdhip64.so.5",
        "/opt/rocm/lib/libamdhip64.so",
    ]);
    if lib.is_null() {
        return None;
    }
    let hip_get_device_count: unsafe extern "C" fn(*mut c_int) -> HipError =
        load_sym(lib, "hipGetDeviceCount")?;
    let hip_set_device: unsafe extern "C" fn(c_int) -> HipError = load_sym(lib, "hipSetDevice")?;
    let hip_malloc = load_sym(lib, "hipMalloc")?;
    let hip_free = load_sym(lib, "hipFree")?;
    let hip_memcpy = load_sym(lib, "hipMemcpy")?;
    let hip_memset = load_sym(lib, "hipMemset")?;
    let hip_device_synchronize = load_sym(lib, "hipDeviceSynchronize")?;
    let hip_module_load_data = load_sym(lib, "hipModuleLoadData")?;
    let hip_module_get_function = load_sym(lib, "hipModuleGetFunction")?;
    let hip_module_launch_kernel = load_sym(lib, "hipModuleLaunchKernel")?;

    let mut count: c_int = 0;
    if hip_get_device_count(&mut count) != 0 || count <= 0 {
        return None;
    }
    if hip_set_device(0) != 0 {
        return None;
    }

    let mut device_name = "AMD GPU Device 0".to_string();
    if let Some(hip_dev_name) =
        load_sym::<unsafe extern "C" fn(*mut c_char, c_int, c_int) -> HipError>(
            lib,
            "hipDeviceGetName",
        )
    {
        let mut buf = [0u8; 256];
        if hip_dev_name(buf.as_mut_ptr() as *mut c_char, 255, 0) == 0 {
            let nul = buf.iter().position(|&b| b == 0).unwrap_or(255);
            device_name = String::from_utf8_lossy(&buf[..nul]).to_string();
        }
    }
    let mut vram: u64 = 0;
    if let Some(hip_mem_info) =
        load_sym::<unsafe extern "C" fn(*mut usize, *mut usize) -> HipError>(lib, "hipMemGetInfo")
    {
        let mut free_b: usize = 0;
        let mut total_b: usize = 0;
        if hip_mem_info(&mut free_b, &mut total_b) == 0 {
            vram = total_b as u64;
        }
    }
    let mut warp_size: c_int = 64;
    if let Some(hip_get_attr) =
        load_sym::<unsafe extern "C" fn(*mut c_int, c_int, c_int) -> HipError>(
            lib,
            "hipDeviceGetAttribute",
        )
    {
        let _ = hip_get_attr(&mut warp_size, 87, 0); // hipDeviceAttributeWarpSize
        if warp_size != 32 && warp_size != 64 {
            warp_size = 64;
        }
    }

    let caps = GPU_CAP_HARDWARE_GPU
        | GPU_CAP_SHARED_MEM
        | GPU_CAP_SUBGROUP_SHUFFLE
        | GPU_CAP_ATOMICS_F32
        | GPU_CAP_F16
        | GPU_CAP_BF16
        | GPU_CAP_F64
        | GPU_CAP_MATRIX_F16
        | GPU_CAP_MATRIX_BF16
        | GPU_CAP_GRAPH_CAPTURE;

    Some(GpuState {
        backend: Backend::Rocm(RocmApi {
            _lib: lib,
            hip_malloc,
            hip_free,
            hip_memcpy,
            hip_memset,
            hip_device_synchronize,
            hip_module_load_data,
            hip_module_get_function,
            hip_module_launch_kernel,
        }),
        backend_kind: GPU_BACKEND_ROCM,
        backend_name: "rocm-hip".to_string(),
        device_name,
        device_count: count as i64,
        vram_bytes: vram,
        subgroup_size: warp_size as i64,
        capabilities: caps,
        kernels: Mutex::new(HashMap::new()),
        cpu_allocs: Mutex::new(HashMap::new()),
    })
}

#[cfg(unix)]
unsafe fn try_init_level_zero() -> Option<GpuState> {
    let lib = try_dlopen(&["libze_loader.so.1", "libze_loader.so"]);
    if lib.is_null() {
        return None;
    }
    let ze_init: unsafe extern "C" fn(u32) -> ZeResult = load_sym(lib, "zeInit")?;
    let ze_driver_get: unsafe extern "C" fn(*mut u32, *mut *mut c_void) -> ZeResult =
        load_sym(lib, "zeDriverGet")?;
    let ze_device_get: unsafe extern "C" fn(*mut c_void, *mut u32, *mut *mut c_void) -> ZeResult =
        load_sym(lib, "zeDeviceGet")?;
    let ze_context_create: unsafe extern "C" fn(
        *mut c_void,
        *const ZeContextDesc,
        *mut *mut c_void,
    ) -> ZeResult = load_sym(lib, "zeContextCreate")?;
    let ze_cmd_list_imm: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        *const ZeCommandQueueDesc,
        *mut *mut c_void,
    ) -> ZeResult = load_sym(lib, "zeCommandListCreateImmediate")?;
    let ze_mem_alloc_device = load_sym(lib, "zeMemAllocDevice")?;
    let ze_mem_free = load_sym(lib, "zeMemFree")?;
    let ze_cmd_append_copy = load_sym(lib, "zeCommandListAppendMemoryCopy")?;
    let ze_cmd_append_fill = load_sym(lib, "zeCommandListAppendMemoryFill")?;
    let ze_cmd_host_sync = load_sym(lib, "zeCommandListHostSynchronize")?;
    let ze_module_create = load_sym(lib, "zeModuleCreate")?;
    let ze_kernel_create = load_sym(lib, "zeKernelCreate")?;
    let ze_kernel_set_arg = load_sym(lib, "zeKernelSetArgumentValue")?;
    let ze_kernel_set_group_size = load_sym(lib, "zeKernelSetGroupSize")?;
    let ze_cmd_append_launch = load_sym(lib, "zeCommandListAppendLaunchKernel")?;

    if ze_init(1) != 0 {
        return None;
    }
    let mut drv_count: u32 = 0;
    if ze_driver_get(&mut drv_count, ptr::null_mut()) != 0 || drv_count == 0 {
        return None;
    }
    let mut drivers = vec![ptr::null_mut(); drv_count as usize];
    if ze_driver_get(&mut drv_count, drivers.as_mut_ptr()) != 0 {
        return None;
    }

    let mut chosen_drv: *mut c_void = ptr::null_mut();
    let mut chosen_dev: *mut c_void = ptr::null_mut();
    let mut total_devs: i64 = 0;
    for drv in drivers {
        let mut dcount: u32 = 0;
        if ze_device_get(drv, &mut dcount, ptr::null_mut()) == 0 && dcount > 0 {
            let mut devs = vec![ptr::null_mut(); dcount as usize];
            if ze_device_get(drv, &mut dcount, devs.as_mut_ptr()) == 0 {
                total_devs += dcount as i64;
                if chosen_dev.is_null() {
                    chosen_drv = drv;
                    chosen_dev = devs[0];
                }
            }
        }
    }
    if chosen_dev.is_null() {
        return None;
    }

    let ctx_desc = ZeContextDesc {
        stype: 0x1, // ZE_STRUCTURE_TYPE_CONTEXT_DESC
        pnext: ptr::null(),
        flags: 0,
    };
    let mut context = ptr::null_mut();
    if ze_context_create(chosen_drv, &ctx_desc, &mut context) != 0 || context.is_null() {
        return None;
    }
    let q_desc = ZeCommandQueueDesc {
        stype: 0x3, // ZE_STRUCTURE_TYPE_COMMAND_QUEUE_DESC
        pnext: ptr::null(),
        ordinal: 0,
        index: 0,
        flags: 0,
        mode: 1, // ZE_COMMAND_QUEUE_MODE_SYNCHRONOUS
        priority: 0,
    };
    let mut cmd_list = ptr::null_mut();
    if ze_cmd_list_imm(context, chosen_dev, &q_desc, &mut cmd_list) != 0 || cmd_list.is_null() {
        return None;
    }

    let caps = GPU_CAP_HARDWARE_GPU
        | GPU_CAP_SHARED_MEM
        | GPU_CAP_SUBGROUP_SHUFFLE
        | GPU_CAP_ATOMICS_F32
        | GPU_CAP_F16
        | GPU_CAP_BF16
        | GPU_CAP_MATRIX_F16
        | GPU_CAP_MATRIX_BF16
        | GPU_CAP_GRAPH_CAPTURE;

    Some(GpuState {
        backend: Backend::LevelZero(LevelZeroApi {
            _lib: lib,
            context,
            device: chosen_dev,
            cmd_list,
            ze_mem_alloc_device,
            ze_mem_free,
            ze_cmd_append_copy,
            ze_cmd_append_fill,
            ze_cmd_host_sync,
            ze_module_create,
            ze_kernel_create,
            ze_kernel_set_arg,
            ze_kernel_set_group_size,
            ze_cmd_append_launch,
        }),
        backend_kind: GPU_BACKEND_LEVEL_ZERO,
        backend_name: "level-zero".to_string(),
        device_name: "Intel GPU (Level Zero)".to_string(),
        device_count: total_devs,
        vram_bytes: 0,
        subgroup_size: 16,
        capabilities: caps,
        kernels: Mutex::new(HashMap::new()),
        cpu_allocs: Mutex::new(HashMap::new()),
    })
}

fn gpu_state() -> &'static GpuState {
    GPU_STATE.get_or_init(|| {
        let force_cpu = std::env::var("DEMANTOID_GPU_BACKEND")
            .map(|v| v.eq_ignore_ascii_case("cpu"))
            .unwrap_or(false);
        if !force_cpu {
            #[cfg(unix)]
            unsafe {
                if let Some(st) = try_init_cuda() {
                    return st;
                }
                if let Some(st) = try_init_rocm() {
                    return st;
                }
                if let Some(st) = try_init_level_zero() {
                    return st;
                }
            }
        }
        GpuState {
            backend: Backend::CpuFallback,
            backend_kind: GPU_BACKEND_CPU,
            backend_name: "cpu-fallback".to_string(),
            device_name: "Host CPU (SIMD Fallback)".to_string(),
            device_count: 0,
            vram_bytes: 0,
            subgroup_size: 8,
            capabilities: GPU_CAP_F16 | GPU_CAP_BF16 | GPU_CAP_F64,
            kernels: Mutex::new(HashMap::new()),
            cpu_allocs: Mutex::new(HashMap::new()),
        }
    })
}

fn gpu_cap_bit(name: &str) -> Option<u64> {
    match name.trim().to_ascii_lowercase().as_str() {
        "f16" | "fp16" | "float16" => Some(GPU_CAP_F16),
        "bf16" | "bfloat16" => Some(GPU_CAP_BF16),
        "fp8" | "f8" | "f8e4m3" | "f8e5m2" => Some(GPU_CAP_FP8),
        "fp4" | "f4" | "f4e2m1" => Some(GPU_CAP_FP4),
        "f64" | "fp64" | "float64" => Some(GPU_CAP_F64),
        "matrix_f16" | "matrix_fp16" => Some(GPU_CAP_MATRIX_F16),
        "matrix_bf16" => Some(GPU_CAP_MATRIX_BF16),
        "matrix_fp8" => Some(GPU_CAP_MATRIX_FP8),
        "matrix_fp4" => Some(GPU_CAP_MATRIX_FP4),
        "subgroup" | "subgroup_shuffle" | "subgroup_reduce" => Some(GPU_CAP_SUBGROUP_SHUFFLE),
        "async_copy" => Some(GPU_CAP_ASYNC_COPY),
        "graph" | "graph_capture" => Some(GPU_CAP_GRAPH_CAPTURE),
        "gpu" | "hardware_gpu" => Some(GPU_CAP_HARDWARE_GPU),
        "shared_mem" | "shared" => Some(GPU_CAP_SHARED_MEM),
        "atomics_f32" | "atomic_f32" => Some(GPU_CAP_ATOMICS_F32),
        _ => None,
    }
}

// ==================== Public C-ABI Exports (`dm_gpu_*`) ====================

#[no_mangle]
pub extern "C" fn dm_gpu_available() -> i64 {
    if (gpu_state().capabilities & GPU_CAP_HARDWARE_GPU) != 0 {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn dm_gpu_device_count() -> i64 {
    gpu_state().device_count
}

#[no_mangle]
pub extern "C" fn dm_gpu_backend_kind() -> i64 {
    gpu_state().backend_kind
}

#[no_mangle]
pub extern "C" fn dm_gpu_capability_mask() -> u64 {
    gpu_state().capabilities
}

#[no_mangle]
pub unsafe extern "C" fn dm_gpu_has_capability(name: *const DmStr) -> bool {
    if name.is_null() {
        return false;
    }
    let view = &*name;
    if view.ptr.is_null() || view.len == 0 {
        return false;
    }
    let Ok(s) = core::str::from_utf8(core::slice::from_raw_parts(view.ptr, view.len)) else {
        return false;
    };
    match gpu_cap_bit(s) {
        Some(bit) => (gpu_state().capabilities & bit) != 0,
        None => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_gpu_device_name(out: *mut DmString) {
    if out.is_null() {
        return;
    }
    let s = &gpu_state().device_name;
    *out = dm_string_from_bytes(s.as_ptr() as *const c_char, s.len());
}

#[no_mangle]
pub unsafe extern "C" fn dm_gpu_backend_name(out: *mut DmString) {
    if out.is_null() {
        return;
    }
    let s = &gpu_state().backend_name;
    *out = dm_string_from_bytes(s.as_ptr() as *const c_char, s.len());
}

#[no_mangle]
pub extern "C" fn dm_gpu_vram_bytes() -> u64 {
    gpu_state().vram_bytes
}

#[no_mangle]
pub extern "C" fn dm_gpu_subgroup_size() -> i64 {
    gpu_state().subgroup_size
}

#[no_mangle]
pub unsafe extern "C" fn dm_gpu_alloc(bytes: u64) -> *mut c_void {
    let sz = (bytes as usize).max(1);
    let st = gpu_state();
    match &st.backend {
        Backend::Cuda(cu) => {
            let _ = (cu.cu_ctx_set_current)(cu.ctx);
            let mut dptr: CuDevicePtr = 0;
            if (cu.cu_mem_alloc)(&mut dptr, sz) == 0 {
                let _ = (cu.cu_memset_d8)(dptr, 0, sz);
                dptr as *mut c_void
            } else {
                ptr::null_mut()
            }
        }
        Backend::Rocm(hip) => {
            let mut dptr: *mut c_void = ptr::null_mut();
            if (hip.hip_malloc)(&mut dptr, sz) == 0 {
                let _ = (hip.hip_memset)(dptr, 0, sz);
                dptr
            } else {
                ptr::null_mut()
            }
        }
        Backend::LevelZero(ze) => {
            let desc = ZeDeviceMemAllocDesc {
                stype: 0xD, // ZE_STRUCTURE_TYPE_DEVICE_MEM_ALLOC_DESC
                pnext: ptr::null(),
                flags: 0,
                ordinal: 0,
            };
            let mut dptr: *mut c_void = ptr::null_mut();
            if (ze.ze_mem_alloc_device)(ze.context, &desc, sz, 64, ze.device, &mut dptr) == 0 {
                let zero: u8 = 0;
                let _ = (ze.ze_cmd_append_fill)(
                    ze.cmd_list,
                    dptr,
                    &zero as *const u8 as *const c_void,
                    1,
                    sz,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                );
                let _ = (ze.ze_cmd_host_sync)(ze.cmd_list, u64::MAX);
                dptr
            } else {
                ptr::null_mut()
            }
        }
        Backend::CpuFallback => {
            let Ok(layout) = Layout::from_size_align(sz, 64) else {
                return ptr::null_mut();
            };
            let p = alloc_zeroed(layout) as *mut c_void;
            if !p.is_null() {
                if let Ok(mut map) = st.cpu_allocs.lock() {
                    map.insert(p as usize, sz);
                }
            }
            p
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_gpu_free(ptr_dev: *mut c_void) {
    if ptr_dev.is_null() {
        return;
    }
    let st = gpu_state();
    match &st.backend {
        Backend::Cuda(cu) => {
            let _ = (cu.cu_ctx_set_current)(cu.ctx);
            let _ = (cu.cu_mem_free)(ptr_dev as CuDevicePtr);
        }
        Backend::Rocm(hip) => {
            let _ = (hip.hip_free)(ptr_dev);
        }
        Backend::LevelZero(ze) => {
            let _ = (ze.ze_mem_free)(ze.context, ptr_dev);
        }
        Backend::CpuFallback => {
            if let Ok(mut map) = st.cpu_allocs.lock() {
                if let Some(sz) = map.remove(&(ptr_dev as usize)) {
                    if let Ok(layout) = Layout::from_size_align(sz, 64) {
                        dealloc(ptr_dev as *mut u8, layout);
                    }
                }
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_gpu_copy_h2d(dst_dev: *mut c_void, src_host: *const c_void, bytes: u64) {
    if dst_dev.is_null() || src_host.is_null() || bytes == 0 {
        return;
    }
    let sz = bytes as usize;
    let st = gpu_state();
    match &st.backend {
        Backend::Cuda(cu) => {
            let _ = (cu.cu_ctx_set_current)(cu.ctx);
            let _ = (cu.cu_memcpy_h2d)(dst_dev as CuDevicePtr, src_host, sz);
        }
        Backend::Rocm(hip) => {
            let _ = (hip.hip_memcpy)(dst_dev, src_host, sz, 1); // hipMemcpyHostToDevice = 1
        }
        Backend::LevelZero(ze) => {
            let _ = (ze.ze_cmd_append_copy)(
                ze.cmd_list,
                dst_dev,
                src_host,
                sz,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
            );
            let _ = (ze.ze_cmd_host_sync)(ze.cmd_list, u64::MAX);
        }
        Backend::CpuFallback => {
            ptr::copy_nonoverlapping(src_host as *const u8, dst_dev as *mut u8, sz);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_gpu_copy_d2h(dst_host: *mut c_void, src_dev: *const c_void, bytes: u64) {
    if dst_host.is_null() || src_dev.is_null() || bytes == 0 {
        return;
    }
    let sz = bytes as usize;
    let st = gpu_state();
    match &st.backend {
        Backend::Cuda(cu) => {
            let _ = (cu.cu_ctx_set_current)(cu.ctx);
            let _ = (cu.cu_memcpy_d2h)(dst_host, src_dev as CuDevicePtr, sz);
        }
        Backend::Rocm(hip) => {
            let _ = (hip.hip_memcpy)(dst_host, src_dev, sz, 2); // hipMemcpyDeviceToHost = 2
        }
        Backend::LevelZero(ze) => {
            let _ = (ze.ze_cmd_append_copy)(
                ze.cmd_list,
                dst_host,
                src_dev,
                sz,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
            );
            let _ = (ze.ze_cmd_host_sync)(ze.cmd_list, u64::MAX);
        }
        Backend::CpuFallback => {
            ptr::copy_nonoverlapping(src_dev as *const u8, dst_host as *mut u8, sz);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_gpu_copy_d2d(dst_dev: *mut c_void, src_dev: *const c_void, bytes: u64) {
    if dst_dev.is_null() || src_dev.is_null() || bytes == 0 {
        return;
    }
    let sz = bytes as usize;
    let st = gpu_state();
    match &st.backend {
        Backend::Cuda(cu) => {
            let _ = (cu.cu_ctx_set_current)(cu.ctx);
            let _ = (cu.cu_memcpy_d2d)(dst_dev as CuDevicePtr, src_dev as CuDevicePtr, sz);
        }
        Backend::Rocm(hip) => {
            let _ = (hip.hip_memcpy)(dst_dev, src_dev, sz, 3); // hipMemcpyDeviceToDevice = 3
        }
        Backend::LevelZero(ze) => {
            let _ = (ze.ze_cmd_append_copy)(
                ze.cmd_list,
                dst_dev,
                src_dev,
                sz,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
            );
            let _ = (ze.ze_cmd_host_sync)(ze.cmd_list, u64::MAX);
        }
        Backend::CpuFallback => {
            ptr::copy_nonoverlapping(src_dev as *const u8, dst_dev as *mut u8, sz);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_gpu_memset_zero(dst_dev: *mut c_void, bytes: u64) {
    if dst_dev.is_null() || bytes == 0 {
        return;
    }
    let sz = bytes as usize;
    let st = gpu_state();
    match &st.backend {
        Backend::Cuda(cu) => {
            let _ = (cu.cu_ctx_set_current)(cu.ctx);
            let _ = (cu.cu_memset_d8)(dst_dev as CuDevicePtr, 0, sz);
        }
        Backend::Rocm(hip) => {
            let _ = (hip.hip_memset)(dst_dev, 0, sz);
        }
        Backend::LevelZero(ze) => {
            let zero: u8 = 0;
            let _ = (ze.ze_cmd_append_fill)(
                ze.cmd_list,
                dst_dev,
                &zero as *const u8 as *const c_void,
                1,
                sz,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
            );
            let _ = (ze.ze_cmd_host_sync)(ze.cmd_list, u64::MAX);
        }
        Backend::CpuFallback => {
            ptr::write_bytes(dst_dev as *mut u8, 0, sz);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_gpu_sync() {
    let st = gpu_state();
    match &st.backend {
        Backend::Cuda(cu) => {
            let _ = (cu.cu_ctx_set_current)(cu.ctx);
            let _ = (cu.cu_ctx_synchronize)();
        }
        Backend::Rocm(hip) => {
            let _ = (hip.hip_device_synchronize)();
        }
        Backend::LevelZero(ze) => {
            let _ = (ze.ze_cmd_host_sync)(ze.cmd_list, u64::MAX);
        }
        Backend::CpuFallback => {}
    }
}

pub type CpuKernelFallbackFn =
    unsafe extern "C" fn(u32, u32, u32, u32, u32, u32, *mut *mut c_void);

/// Launches a compiled Demantoid GPU kernel on the active vendor-neutral backend
/// (CUDA PTX, ROCm HSACO, Intel Level Zero SPIR-V, or host CPU fallback).
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn dm_gpu_launch_kernel(
    kernel_name_ptr: *const u8,
    kernel_name_len: usize,
    ptx_ptr: *const u8,
    ptx_len: usize,
    hsaco_ptr: *const u8,
    hsaco_len: usize,
    spv_ptr: *const u8,
    spv_len: usize,
    grid_x: u32,
    grid_y: u32,
    grid_z: u32,
    block_x: u32,
    block_y: u32,
    block_z: u32,
    kernel_params: *mut *mut c_void,
    arg_sizes: *const u32,
    num_params: usize,
    cpu_fallback: Option<CpuKernelFallbackFn>,
) -> i64 {
    let gx = grid_x.max(1);
    let gy = grid_y.max(1);
    let gz = grid_z.max(1);
    let bx = block_x.max(1);
    let by = block_y.max(1);
    let bz = block_z.max(1);

    let kname = if !kernel_name_ptr.is_null() && kernel_name_len > 0 {
        let slice = core::slice::from_raw_parts(kernel_name_ptr, kernel_name_len);
        core::str::from_utf8(slice).unwrap_or("kernel")
    } else {
        "kernel"
    };

    let st = gpu_state();
    match &st.backend {
        Backend::Cuda(cu) if !ptx_ptr.is_null() && ptx_len > 0 => {
            let _ = (cu.cu_ctx_set_current)(cu.ctx);
            let func_ptr = {
                let mut cache = st.kernels.lock().unwrap();
                if let Some(entry) = cache.get(kname) {
                    entry.func as *mut c_void
                } else {
                    let mut ptx_buf = Vec::with_capacity(ptx_len + 1);
                    ptx_buf.extend_from_slice(core::slice::from_raw_parts(ptx_ptr, ptx_len));
                    if !ptx_buf.ends_with(&[0]) {
                        ptx_buf.push(0);
                    }
                    let mut module: *mut c_void = ptr::null_mut();
                    let rc = (cu.cu_module_load_data)(&mut module, ptx_buf.as_ptr() as *const c_void);
                    if rc != 0 || module.is_null() {
                        return rc as i64;
                    }
                    let Ok(cname) = CString::new(kname) else {
                        return -1;
                    };
                    let mut func: *mut c_void = ptr::null_mut();
                    let rc2 = (cu.cu_module_get_function)(&mut func, module, cname.as_ptr());
                    if rc2 != 0 || func.is_null() {
                        return rc2 as i64;
                    }
                    cache.insert(
                        kname.to_string(),
                        CachedKernel {
                            _module: module as usize,
                            func: func as usize,
                        },
                    );
                    func
                }
            };
            let rc = (cu.cu_launch_kernel)(
                func_ptr,
                gx,
                gy,
                gz,
                bx,
                by,
                bz,
                0,
                ptr::null_mut(),
                kernel_params,
                ptr::null_mut(),
            );
            if rc != 0 {
                return rc as i64;
            }
            let _ = (cu.cu_ctx_synchronize)();
            0
        }
        Backend::Rocm(hip) if !hsaco_ptr.is_null() && hsaco_len > 0 => {
            let func_ptr = {
                let mut cache = st.kernels.lock().unwrap();
                if let Some(entry) = cache.get(kname) {
                    entry.func as *mut c_void
                } else {
                    let mut module: *mut c_void = ptr::null_mut();
                    let rc = (hip.hip_module_load_data)(&mut module, hsaco_ptr as *const c_void);
                    if rc != 0 || module.is_null() {
                        return rc as i64;
                    }
                    let Ok(cname) = CString::new(kname) else {
                        return -1;
                    };
                    let mut func: *mut c_void = ptr::null_mut();
                    let rc2 = (hip.hip_module_get_function)(&mut func, module, cname.as_ptr());
                    if rc2 != 0 || func.is_null() {
                        return rc2 as i64;
                    }
                    cache.insert(
                        kname.to_string(),
                        CachedKernel {
                            _module: module as usize,
                            func: func as usize,
                        },
                    );
                    func
                }
            };
            let rc = (hip.hip_module_launch_kernel)(
                func_ptr,
                gx,
                gy,
                gz,
                bx,
                by,
                bz,
                0,
                ptr::null_mut(),
                kernel_params,
                ptr::null_mut(),
            );
            if rc != 0 {
                return rc as i64;
            }
            let _ = (hip.hip_device_synchronize)();
            0
        }
        Backend::LevelZero(ze) if !spv_ptr.is_null() && spv_len > 0 => {
            let kernel_ptr = {
                let mut cache = st.kernels.lock().unwrap();
                if let Some(entry) = cache.get(kname) {
                    entry.func as *mut c_void
                } else {
                    let mod_desc = ZeModuleDesc {
                        stype: 0x16, // ZE_STRUCTURE_TYPE_MODULE_DESC
                        pnext: ptr::null(),
                        format: 1, // ZE_MODULE_FORMAT_IL_SPIRV
                        input_size: spv_len,
                        p_input_module: spv_ptr,
                        p_build_flags: ptr::null(),
                        p_constants: ptr::null(),
                    };
                    let mut module: *mut c_void = ptr::null_mut();
                    let rc = (ze.ze_module_create)(
                        ze.context,
                        ze.device,
                        &mod_desc,
                        &mut module,
                        ptr::null_mut(),
                    );
                    if rc != 0 || module.is_null() {
                        return rc as i64;
                    }
                    let Ok(cname) = CString::new(kname) else {
                        return -1;
                    };
                    let kdesc = ZeKernelDesc {
                        stype: 0x19, // ZE_STRUCTURE_TYPE_KERNEL_DESC
                        pnext: ptr::null(),
                        flags: 0,
                        p_kernel_name: cname.as_ptr(),
                    };
                    let mut kernel: *mut c_void = ptr::null_mut();
                    let rc2 = (ze.ze_kernel_create)(module, &kdesc, &mut kernel);
                    if rc2 != 0 || kernel.is_null() {
                        return rc2 as i64;
                    }
                    cache.insert(
                        kname.to_string(),
                        CachedKernel {
                            _module: module as usize,
                            func: kernel as usize,
                        },
                    );
                    kernel
                }
            };
            if !kernel_params.is_null() && !arg_sizes.is_null() {
                for idx in 0..num_params {
                    let sz = *arg_sizes.add(idx) as usize;
                    let arg_ptr = *kernel_params.add(idx);
                    let rc = (ze.ze_kernel_set_arg)(kernel_ptr, idx as u32, sz, arg_ptr);
                    if rc != 0 {
                        return rc as i64;
                    }
                }
            }
            let _ = (ze.ze_kernel_set_group_size)(kernel_ptr, bx, by, bz);
            let gc = ZeGroupCount {
                group_count_x: gx,
                group_count_y: gy,
                group_count_z: gz,
            };
            let rc = (ze.ze_cmd_append_launch)(
                ze.cmd_list,
                kernel_ptr,
                &gc,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
            );
            if rc != 0 {
                return rc as i64;
            }
            let _ = (ze.ze_cmd_host_sync)(ze.cmd_list, u64::MAX);
            0
        }
        _ => {
            if let Some(f) = cpu_fallback {
                f(gx, gy, gz, bx, by, bz, kernel_params);
                0
            } else {
                -2
            }
        }
    }
}

// ==================== OCP FP8 (E4M3FN, E5M2) & FP4 (E2M1) Codecs ====================

/// OCP FP8 E4M3FN (`1 sign, 4 exp bias=7, 3 mantissa`, max `448.0`, NaN=`0x7F`/`0xFF`).
#[no_mangle]
pub extern "C" fn dm_f32_to_f8e4m3(x: f32) -> u8 {
    let bits = x.to_bits();
    let sign = ((bits >> 31) & 1) as u8;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x7F_FFFF;

    // NaN -> 0x7F (preserving sign)
    if exp == 0xFF && mant != 0 {
        return (sign << 7) | 0x7F;
    }
    // Saturate Inf or > 448.0 to max finite 0x7E (448.0)
    let abs_x = x.abs();
    if abs_x >= 448.0 {
        return (sign << 7) | 0x7E;
    }
    if abs_x == 0.0 {
        return sign << 7;
    }

    let unbiased = exp - 127;
    let e4 = unbiased + 7;
    if e4 <= 0 {
        // Subnormal: value = m / 2^9 = m / 512
        let scaled = abs_x * 512.0;
        let q = scaled.round_ties_even() as i32;
        if q <= 0 {
            return sign << 7;
        }
        if q >= 8 {
            return (sign << 7) | (1 << 3);
        }
        return (sign << 7) | (q as u8);
    }
    // Normal: round 23-bit mantissa to 3 bits (round-to-nearest-even)
    let shift = 20;
    let half = 1u32 << (shift - 1);
    let m_top = mant >> shift;
    let rem = mant & ((1u32 << shift) - 1);
    let mut m3 = m_top;
    if rem > half || (rem == half && (m_top & 1) != 0) {
        m3 += 1;
    }
    let mut final_e = e4 as u32;
    if m3 >= 8 {
        m3 = 0;
        final_e += 1;
    }
    if final_e >= 15 && m3 >= 7 {
        return (sign << 7) | 0x7E;
    }
    (sign << 7) | ((final_e as u8) << 3) | (m3 as u8)
}

#[no_mangle]
pub extern "C" fn dm_f8e4m3_to_f32(b: u8) -> f32 {
    let sign = if (b & 0x80) != 0 { -1.0_f32 } else { 1.0_f32 };
    let exp = (b >> 3) & 0x0F;
    let mant = b & 0x07;
    if exp == 0x0F && mant == 0x07 {
        return f32::NAN;
    }
    if exp == 0 {
        if mant == 0 {
            return if (b & 0x80) != 0 { -0.0_f32 } else { 0.0_f32 };
        }
        return sign * (mant as f32) * (1.0_f32 / 512.0_f32);
    }
    let e_val = (exp as i32) - 7;
    let m_val = 1.0_f32 + (mant as f32) * 0.125_f32;
    sign * m_val * (2.0_f32).powi(e_val)
}

/// OCP FP8 E5M2 (`1 sign, 5 exp bias=15, 2 mantissa`, IEEE-compatible top byte of FP16).
#[no_mangle]
pub extern "C" fn dm_f32_to_f8e5m2(x: f32) -> u8 {
    let bits = x.to_bits();
    let sign = ((bits >> 31) & 1) as u8;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x7F_FFFF;

    if exp == 0xFF {
        return if mant != 0 {
            (sign << 7) | 0x7F // NaN
        } else {
            (sign << 7) | 0x7C // Inf
        };
    }
    let abs_x = x.abs();
    if abs_x == 0.0 {
        return sign << 7;
    }
    if abs_x >= 57344.0 {
        return (sign << 7) | 0x7B; // Max finite 57344.0
    }
    let e5 = (exp - 127) + 15;
    if e5 <= 0 {
        let q = (abs_x * 65536.0_f32).round_ties_even() as i32;
        if q <= 0 {
            return sign << 7;
        }
        if q >= 4 {
            return (sign << 7) | (1 << 2);
        }
        return (sign << 7) | (q as u8);
    }
    let shift = 21;
    let half = 1u32 << (shift - 1);
    let m_top = mant >> shift;
    let rem = mant & ((1u32 << shift) - 1);
    let mut m2 = m_top;
    if rem > half || (rem == half && (m_top & 1) != 0) {
        m2 += 1;
    }
    let mut final_e = e5 as u32;
    if m2 >= 4 {
        m2 = 0;
        final_e += 1;
    }
    if final_e >= 31 {
        return (sign << 7) | 0x7B;
    }
    (sign << 7) | ((final_e as u8) << 2) | (m2 as u8)
}

#[no_mangle]
pub extern "C" fn dm_f8e5m2_to_f32(b: u8) -> f32 {
    let sign = if (b & 0x80) != 0 { -1.0_f32 } else { 1.0_f32 };
    let exp = (b >> 2) & 0x1F;
    let mant = b & 0x03;
    if exp == 0x1F {
        return if mant == 0 {
            sign * f32::INFINITY
        } else {
            f32::NAN
        };
    }
    if exp == 0 {
        if mant == 0 {
            return if (b & 0x80) != 0 { -0.0_f32 } else { 0.0_f32 };
        }
        return sign * (mant as f32) * (1.0_f32 / 65536.0_f32);
    }
    let e_val = (exp as i32) - 15;
    let m_val = 1.0_f32 + (mant as f32) * 0.25_f32;
    sign * m_val * (2.0_f32).powi(e_val)
}

const FP4_E2M1_TABLE: [f32; 16] = [
    0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, -0.0, -0.5, -1.0, -1.5, -2.0, -3.0, -4.0, -6.0,
];

/// OCP MXFP4 E2M1 (`1 sign, 2 exp bias=1, 1 mantissa`), stored in low 4 bits (`0..=15`).
#[no_mangle]
pub extern "C" fn dm_f32_to_f4e2m1(x: f32) -> u8 {
    let sign: u8 = if x.is_sign_negative() { 0x08 } else { 0x00 };
    let a = x.abs();
    // Exact round-to-nearest-even midpoints between {0, 0.5, 1, 1.5, 2, 3, 4, 6}
    let mag: u8 = if a <= 0.25 {
        0 // 0.0 (even)
    } else if a < 0.75 {
        1 // 0.5
    } else if a <= 1.25 {
        2 // 1.0 (even)
    } else if a < 1.75 {
        3 // 1.5
    } else if a <= 2.5 {
        4 // 2.0 (even)
    } else if a < 3.5 {
        5 // 3.0
    } else if a <= 5.0 {
        6 // 4.0 (even)
    } else {
        7 // 6.0
    };
    sign | mag
}

#[no_mangle]
pub extern "C" fn dm_f4e2m1_to_f32(b: u8) -> f32 {
    FP4_E2M1_TABLE[(b & 0x0F) as usize]
}

#[no_mangle]
pub extern "C" fn dm_fp4x2_pack(lo: u8, hi: u8) -> u8 {
    (lo & 0x0F) | ((hi & 0x0F) << 4)
}

#[no_mangle]
pub extern "C" fn dm_fp4x2_lo(packed: u8) -> u8 {
    packed & 0x0F
}

#[no_mangle]
pub extern "C" fn dm_fp4x2_hi(packed: u8) -> u8 {
    (packed >> 4) & 0x0F
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fp8_and_fp4_exact_roundtrips() {
        // FP8 E4M3FN
        for &v in &[0.0_f32, 0.5, 1.0, 1.5, -2.25, 16.0, 448.0, -448.0] {
            let b = dm_f32_to_f8e4m3(v);
            let back = dm_f8e4m3_to_f32(b);
            assert_eq!(back, v, "E4M3 roundtrip failed for {v} (byte 0x{b:02x})");
        }
        assert!(dm_f8e4m3_to_f32(dm_f32_to_f8e4m3(f32::NAN)).is_nan());
        // Saturation at 448.0
        assert_eq!(dm_f8e4m3_to_f32(dm_f32_to_f8e4m3(1000.0)), 448.0);

        // FP8 E5M2
        for &v in &[0.0_f32, 1.0, -1.5, 256.0, 57344.0, -57344.0] {
            let b = dm_f32_to_f8e5m2(v);
            let back = dm_f8e5m2_to_f32(b);
            assert_eq!(back, v, "E5M2 roundtrip failed for {v} (byte 0x{b:02x})");
        }

        // FP4 E2M1 + packed FP4x2
        for &v in &[0.0_f32, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, -1.5, -6.0] {
            let n = dm_f32_to_f4e2m1(v);
            assert_eq!(dm_f4e2m1_to_f32(n), v, "FP4 roundtrip failed for {v}");
        }
        let packed = dm_fp4x2_pack(dm_f32_to_f4e2m1(1.5), dm_f32_to_f4e2m1(-4.0));
        assert_eq!(dm_f4e2m1_to_f32(dm_fp4x2_lo(packed)), 1.5);
        assert_eq!(dm_f4e2m1_to_f32(dm_fp4x2_hi(packed)), -4.0);
    }

    #[test]
    fn test_gpu_hal_discovery_and_vram_roundtrip() {
        unsafe {
            let avail = dm_gpu_available();
            let caps = dm_gpu_capability_mask();
            let count = dm_gpu_device_count();
            eprintln!(
                "GPU HAL: avail={avail}, count={count}, backend={}, device={}, vram={}MB, caps=0x{caps:x}",
                gpu_state().backend_name,
                gpu_state().device_name,
                dm_gpu_vram_bytes() / (1024 * 1024)
            );
            // Allocate 16 floats on GPU (or CPU fallback), copy H2D -> D2H, verify exact roundtrip!
            let src: [f32; 16] = core::array::from_fn(|i| (i as f32) * 1.5 + 0.25);
            let mut dst = [0.0_f32; 16];
            let bytes = (src.len() * core::mem::size_of::<f32>()) as u64;
            let dptr = dm_gpu_alloc(bytes);
            assert!(!dptr.is_null(), "dm_gpu_alloc must succeed");
            dm_gpu_copy_h2d(dptr, src.as_ptr() as *const c_void, bytes);
            dm_gpu_sync();
            dm_gpu_copy_d2h(dst.as_mut_ptr() as *mut c_void, dptr as *const c_void, bytes);
            dm_gpu_sync();
            dm_gpu_free(dptr);
            assert_eq!(src, dst);
        }
    }
}
