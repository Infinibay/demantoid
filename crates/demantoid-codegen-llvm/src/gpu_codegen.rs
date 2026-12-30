//! Vendor-neutral multi-target LLVM 23 GPU kernel code generator.
//!
//! Compiles a single Demantoid `gpu kernel def` into:
//! - NVIDIA PTX (`nvptx64-nvidia-cuda`) via LLVM 23 `llc -march=nvptx64`
//! - AMD AMDGCN (`amdgcn-amd-amdhsa`) via LLVM 23 `llc -march=amdgcn`
//! - Intel Level Zero SPIR-V (`spirv64-unknown-unknown`) via LLVM 23 `llc -march=spirv64`
//! - Host CPU fallback thunk (native x86_64/aarch64 loop over grid × block)
//!
//! Zero vendor SDKs (`nvcc`, `hipcc`, `icpx`) are ever required at compile time.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use demantoid_ast::*;

static GPU_TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuBackendTarget {
    Nvptx64,
    Amdgcn,
    Spirv64,
    CpuFallback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuScalarTy {
    I1,
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F16,
    BF16,
    F32,
    F64,
}

impl GpuScalarTy {
    pub fn llvm_ty(&self) -> &'static str {
        match self {
            GpuScalarTy::I1 => "i1",
            GpuScalarTy::I8 | GpuScalarTy::U8 => "i8",
            GpuScalarTy::I16 | GpuScalarTy::U16 => "i16",
            GpuScalarTy::I32 | GpuScalarTy::U32 => "i32",
            GpuScalarTy::I64 | GpuScalarTy::U64 => "i64",
            GpuScalarTy::F16 => "half",
            GpuScalarTy::BF16 => "bfloat",
            GpuScalarTy::F32 => "float",
            GpuScalarTy::F64 => "double",
        }
    }

    pub fn byte_size(&self) -> u32 {
        match self {
            GpuScalarTy::I1 | GpuScalarTy::I8 | GpuScalarTy::U8 => 1,
            GpuScalarTy::I16 | GpuScalarTy::U16 | GpuScalarTy::F16 | GpuScalarTy::BF16 => 2,
            GpuScalarTy::I32 | GpuScalarTy::U32 | GpuScalarTy::F32 => 4,
            GpuScalarTy::I64 | GpuScalarTy::U64 | GpuScalarTy::F64 => 8,
        }
    }

    pub fn is_float(&self) -> bool {
        matches!(
            self,
            GpuScalarTy::F16 | GpuScalarTy::BF16 | GpuScalarTy::F32 | GpuScalarTy::F64
        )
    }

    pub fn is_unsigned(&self) -> bool {
        matches!(
            self,
            GpuScalarTy::U8 | GpuScalarTy::U16 | GpuScalarTy::U32 | GpuScalarTy::U64
        )
    }

    pub fn is_int(&self) -> bool {
        !self.is_float() && !matches!(self, GpuScalarTy::I1)
    }

    pub fn int_bits(&self) -> u32 {
        match self {
            GpuScalarTy::I1 => 1,
            GpuScalarTy::I8 | GpuScalarTy::U8 => 8,
            GpuScalarTy::I16 | GpuScalarTy::U16 => 16,
            GpuScalarTy::I32 | GpuScalarTy::U32 => 32,
            GpuScalarTy::I64 | GpuScalarTy::U64 => 64,
            _ => 0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum GpuParamKind {
    Slice { elem: GpuScalarTy, is_mut: bool },
    Scalar(GpuScalarTy),
}

#[derive(Debug, Clone)]
pub struct GpuKernelParam {
    pub name: String,
    pub kind: GpuParamKind,
}

#[derive(Debug, Clone)]
pub struct CompiledGpuKernel {
    pub name: String,
    pub params: Vec<GpuKernelParam>,
    pub nvptx_ir: String,
    pub amdgcn_ir: String,
    pub spirv_ir: String,
    pub ptx_bytes: Vec<u8>,
    pub hsaco_bytes: Vec<u8>,
    pub spv_bytes: Vec<u8>,
    pub cpu_fallback_ir: String,
}

pub fn resolve_gpu_scalar(ty: &TypeExpr) -> Option<GpuScalarTy> {
    match &ty.kind {
        TypeKind::Mut(inner) => resolve_gpu_scalar(inner),
        TypeKind::Named { path, .. } => {
            let name = path.last().map(|s| s.as_str()).unwrap_or("");
            match name {
                "Bool" => Some(GpuScalarTy::I1),
                "Int8" | "I8" => Some(GpuScalarTy::I8),
                "Int16" | "I16" => Some(GpuScalarTy::I16),
                "Int32" | "I32" => Some(GpuScalarTy::I32),
                "Int" | "Int64" | "I64" => Some(GpuScalarTy::I64),
                "UInt8" | "U8" | "Byte" | "Float8E4M3" | "F8E4M3" | "FP8" | "Float8E5M2"
                | "F8E5M2" | "Float4E2M1" | "F4E2M1" | "FP4" | "Float4x2" | "FP4x2" => {
                    Some(GpuScalarTy::U8)
                }
                "UInt16" | "U16" => Some(GpuScalarTy::U16),
                "UInt32" | "U32" => Some(GpuScalarTy::U32),
                "UInt" | "UInt64" | "U64" | "Size" | "USize" => Some(GpuScalarTy::U64),
                "Float16" | "F16" => Some(GpuScalarTy::F16),
                "BFloat16" | "BF16" => Some(GpuScalarTy::BF16),
                "Float32" | "F32" => Some(GpuScalarTy::F32),
                "Float" | "Float64" | "F64" => Some(GpuScalarTy::F64),
                _ => None,
            }
        }
        _ => None,
    }
}

pub fn resolve_gpu_param(p: &Param) -> Option<GpuKernelParam> {
    let Param::Regular { mode, name, ty, .. } = p else {
        return None;
    };
    let is_mut = *mode == ParamMode::Mut || matches!(ty.kind, TypeKind::Mut(_));
    let inner_ty = match &ty.kind {
        TypeKind::Mut(inner) => inner.as_ref(),
        _ => ty,
    };
    if let TypeKind::Named { path, args } = &inner_ty.kind {
        let tname = path.last().map(|s| s.as_str()).unwrap_or("");
        if matches!(tname, "GpuSlice" | "DeviceSlice") {
            let elem = args
                .first()
                .and_then(|a| match a {
                    TypeArg::Type(t) => resolve_gpu_scalar(t),
                    _ => None,
                })
                .unwrap_or(GpuScalarTy::F32);
            return Some(GpuKernelParam {
                name: name.clone(),
                kind: GpuParamKind::Slice { elem, is_mut },
            });
        }
    }
    let scalar = resolve_gpu_scalar(inner_ty)?;
    Some(GpuKernelParam {
        name: name.clone(),
        kind: GpuParamKind::Scalar(scalar),
    })
}

pub fn is_launchable_gpu_kernel(f: &FnDecl) -> bool {
    if !f.modifiers.is_gpu || f.body.is_none() {
        return false;
    }
    if f.modifiers.is_gpu_kernel {
        return true;
    }
    match &f.ret {
        None => true,
        Some(r) => matches!(
            &r.ty.kind,
            TypeKind::Named { path, .. }
                if matches!(path.last().map(|s| s.as_str()), Some("Unit" | "Void"))
        ),
    }
}

#[derive(Clone)]
struct GVal {
    reg: String,
    ty: GpuScalarTy,
}

#[derive(Clone)]
struct GSliceVar {
    ptr_reg: String,
    len_reg: String,
    elem: GpuScalarTy,
    addrspace: &'static str,
}

struct GpuEmitter {
    target: GpuBackendTarget,
    tmp: usize,
    lbl: usize,
    body: String,
    decls: BTreeSet<String>,
    locals: HashMap<String, (String, GpuScalarTy)>, // name -> (alloca_reg, ty)
    slices: HashMap<String, GSliceVar>,
    fast_math: bool,
    terminated: bool,
}

impl GpuEmitter {
    fn new(target: GpuBackendTarget) -> Self {
        Self {
            target,
            tmp: 0,
            lbl: 0,
            body: String::new(),
            decls: BTreeSet::new(),
            locals: HashMap::new(),
            slices: HashMap::new(),
            fast_math: false,
            terminated: false,
        }
    }

    fn fresh(&mut self) -> String {
        self.tmp += 1;
        format!("%t{}", self.tmp)
    }

    fn fresh_lbl(&mut self, prefix: &str) -> String {
        self.lbl += 1;
        format!("{prefix}_{}", self.lbl)
    }

    fn ptr_as(&self) -> &'static str {
        match self.target {
            GpuBackendTarget::CpuFallback => "ptr",
            _ => "ptr addrspace(1)",
        }
    }

    fn local_as_ptr(&self) -> &'static str {
        match self.target {
            GpuBackendTarget::Amdgcn => "ptr addrspace(5)",
            _ => "ptr",
        }
    }

    fn alloca_suffix(&self) -> &'static str {
        match self.target {
            GpuBackendTarget::Amdgcn => ", addrspace(5)",
            _ => "",
        }
    }

    fn fflags(&self) -> &'static str {
        if self.fast_math {
            "fast "
        } else {
            ""
        }
    }

    fn emit_gpu_coord(&mut self, field: &str) -> GVal {
        let t = self.fresh();
        match self.target {
            GpuBackendTarget::CpuFallback => {
                let src = match field {
                    "id" | "global_id" | "global_id_x" => "%__gpu_gid_x",
                    "global_id_y" => "%__gpu_gid_y",
                    "global_id_z" => "%__gpu_gid_z",
                    "block_id" | "block_id_x" => "%__gpu_bid_x",
                    "block_id_y" => "%__gpu_bid_y",
                    "block_id_z" => "%__gpu_bid_z",
                    "thread_id" | "thread_id_x" => "%__gpu_tid_x",
                    "thread_id_y" => "%__gpu_tid_y",
                    "thread_id_z" => "%__gpu_tid_z",
                    "block_dim" | "block_dim_x" => "%__gpu_bdim_x",
                    "block_dim_y" => "%__gpu_bdim_y",
                    "block_dim_z" => "%__gpu_bdim_z",
                    "grid_dim" | "grid_dim_x" => "%__gpu_gdim_x",
                    "grid_dim_y" => "%__gpu_gdim_y",
                    "grid_dim_z" => "%__gpu_gdim_z",
                    "subgroup_size" => return GVal { reg: "8".into(), ty: GpuScalarTy::I64 },
                    "lane_id" => {
                        writeln!(self.body, "  {t} = and i64 %__gpu_tid_x, 7").unwrap();
                        return GVal { reg: t, ty: GpuScalarTy::I64 };
                    }
                    _ => return GVal { reg: "0".into(), ty: GpuScalarTy::I64 },
                };
                return GVal {
                    reg: src.to_string(),
                    ty: GpuScalarTy::I64,
                };
            }
            GpuBackendTarget::Nvptx64 => {
                let call_sreg = |this: &mut Self, sreg: &str| -> String {
                    let decl = format!("declare i32 @llvm.nvvm.read.ptx.sreg.{sreg}()");
                    this.decls.insert(decl);
                    let r32 = this.fresh();
                    let r64 = this.fresh();
                    writeln!(
                        this.body,
                        "  {r32} = call i32 @llvm.nvvm.read.ptx.sreg.{sreg}()"
                    )
                    .unwrap();
                    writeln!(this.body, "  {r64} = zext i32 {r32} to i64").unwrap();
                    r64
                };
                match field {
                    "id" | "global_id" | "global_id_x" => {
                        let b = call_sreg(self, "ctaid.x");
                        let d = call_sreg(self, "ntid.x");
                        let tid = call_sreg(self, "tid.x");
                        let m = self.fresh();
                        writeln!(self.body, "  {m} = mul i64 {b}, {d}").unwrap();
                        writeln!(self.body, "  {t} = add i64 {m}, {tid}").unwrap();
                    }
                    "global_id_y" => {
                        let b = call_sreg(self, "ctaid.y");
                        let d = call_sreg(self, "ntid.y");
                        let tid = call_sreg(self, "tid.y");
                        let m = self.fresh();
                        writeln!(self.body, "  {m} = mul i64 {b}, {d}").unwrap();
                        writeln!(self.body, "  {t} = add i64 {m}, {tid}").unwrap();
                    }
                    "global_id_z" => {
                        let b = call_sreg(self, "ctaid.z");
                        let d = call_sreg(self, "ntid.z");
                        let tid = call_sreg(self, "tid.z");
                        let m = self.fresh();
                        writeln!(self.body, "  {m} = mul i64 {b}, {d}").unwrap();
                        writeln!(self.body, "  {t} = add i64 {m}, {tid}").unwrap();
                    }
                    "block_id" | "block_id_x" => {
                        let r = call_sreg(self, "ctaid.x");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "block_id_y" => {
                        let r = call_sreg(self, "ctaid.y");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "block_id_z" => {
                        let r = call_sreg(self, "ctaid.z");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "thread_id" | "thread_id_x" => {
                        let r = call_sreg(self, "tid.x");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "thread_id_y" => {
                        let r = call_sreg(self, "tid.y");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "thread_id_z" => {
                        let r = call_sreg(self, "tid.z");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "block_dim" | "block_dim_x" => {
                        let r = call_sreg(self, "ntid.x");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "block_dim_y" => {
                        let r = call_sreg(self, "ntid.y");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "block_dim_z" => {
                        let r = call_sreg(self, "ntid.z");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "grid_dim" | "grid_dim_x" => {
                        let r = call_sreg(self, "nctaid.x");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "grid_dim_y" => {
                        let r = call_sreg(self, "nctaid.y");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "grid_dim_z" => {
                        let r = call_sreg(self, "nctaid.z");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "subgroup_size" => {
                        return GVal { reg: "32".into(), ty: GpuScalarTy::I64 };
                    }
                    "lane_id" => {
                        let r = call_sreg(self, "laneid");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    _ => return GVal { reg: "0".into(), ty: GpuScalarTy::I64 },
                }
            }
            GpuBackendTarget::Amdgcn => {
                let call_wg = |this: &mut Self, axis: &str| -> String {
                    let decl = format!("declare i32 @llvm.amdgcn.workgroup.id.{axis}()");
                    this.decls.insert(decl);
                    let r32 = this.fresh();
                    let r64 = this.fresh();
                    writeln!(
                        this.body,
                        "  {r32} = call i32 @llvm.amdgcn.workgroup.id.{axis}()"
                    )
                    .unwrap();
                    writeln!(this.body, "  {r64} = zext i32 {r32} to i64").unwrap();
                    r64
                };
                let call_wi = |this: &mut Self, axis: &str| -> String {
                    let decl = format!("declare i32 @llvm.amdgcn.workitem.id.{axis}()");
                    this.decls.insert(decl);
                    let r32 = this.fresh();
                    let r64 = this.fresh();
                    writeln!(
                        this.body,
                        "  {r32} = call i32 @llvm.amdgcn.workitem.id.{axis}()"
                    )
                    .unwrap();
                    writeln!(this.body, "  {r64} = zext i32 {r32} to i64").unwrap();
                    r64
                };
                let load_hsa_dim16 = |this: &mut Self, byte_off: u32| -> String {
                    this.decls
                        .insert("declare ptr addrspace(4) @llvm.amdgcn.dispatch.ptr()".to_string());
                    let dp = this.fresh();
                    let gep = this.fresh();
                    let v16 = this.fresh();
                    let v64 = this.fresh();
                    writeln!(
                        this.body,
                        "  {dp} = call ptr addrspace(4) @llvm.amdgcn.dispatch.ptr()"
                    )
                    .unwrap();
                    writeln!(
                        this.body,
                        "  {gep} = getelementptr i8, ptr addrspace(4) {dp}, i64 {byte_off}"
                    )
                    .unwrap();
                    writeln!(this.body, "  {v16} = load i16, ptr addrspace(4) {gep}, align 2")
                        .unwrap();
                    writeln!(this.body, "  {v64} = zext i16 {v16} to i64").unwrap();
                    v64
                };
                match field {
                    "id" | "global_id" | "global_id_x" => {
                        let b = call_wg(self, "x");
                        let d = load_hsa_dim16(self, 4);
                        let tid = call_wi(self, "x");
                        let m = self.fresh();
                        writeln!(self.body, "  {m} = mul i64 {b}, {d}").unwrap();
                        writeln!(self.body, "  {t} = add i64 {m}, {tid}").unwrap();
                    }
                    "global_id_y" => {
                        let b = call_wg(self, "y");
                        let d = load_hsa_dim16(self, 6);
                        let tid = call_wi(self, "y");
                        let m = self.fresh();
                        writeln!(self.body, "  {m} = mul i64 {b}, {d}").unwrap();
                        writeln!(self.body, "  {t} = add i64 {m}, {tid}").unwrap();
                    }
                    "block_id" | "block_id_x" => {
                        let r = call_wg(self, "x");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "block_id_y" => {
                        let r = call_wg(self, "y");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "block_id_z" => {
                        let r = call_wg(self, "z");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "thread_id" | "thread_id_x" => {
                        let r = call_wi(self, "x");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "thread_id_y" => {
                        let r = call_wi(self, "y");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "thread_id_z" => {
                        let r = call_wi(self, "z");
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "block_dim" | "block_dim_x" => {
                        let r = load_hsa_dim16(self, 4);
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "block_dim_y" => {
                        let r = load_hsa_dim16(self, 6);
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "block_dim_z" => {
                        let r = load_hsa_dim16(self, 8);
                        return GVal { reg: r, ty: GpuScalarTy::I64 };
                    }
                    "subgroup_size" => {
                        self.decls
                            .insert("declare i32 @llvm.amdgcn.wavefrontsize()".to_string());
                        let w32 = self.fresh();
                        writeln!(self.body, "  {w32} = call i32 @llvm.amdgcn.wavefrontsize()")
                            .unwrap();
                        writeln!(self.body, "  {t} = zext i32 {w32} to i64").unwrap();
                    }
                    "lane_id" => {
                        let wi = call_wi(self, "x");
                        writeln!(self.body, "  {t} = and i64 {wi}, 31").unwrap();
                    }
                    _ => return GVal { reg: "0".into(), ty: GpuScalarTy::I64 },
                }
            }
            GpuBackendTarget::Spirv64 => {
                let (sym, dim) = match field {
                    "id" | "global_id" | "global_id_x" => ("_Z13get_global_idj", 0),
                    "global_id_y" => ("_Z13get_global_idj", 1),
                    "global_id_z" => ("_Z13get_global_idj", 2),
                    "block_id" | "block_id_x" => ("_Z12get_group_idj", 0),
                    "block_id_y" => ("_Z12get_group_idj", 1),
                    "block_id_z" => ("_Z12get_group_idj", 2),
                    "thread_id" | "thread_id_x" => ("_Z12get_local_idj", 0),
                    "thread_id_y" => ("_Z12get_local_idj", 1),
                    "thread_id_z" => ("_Z12get_local_idj", 2),
                    "block_dim" | "block_dim_x" => ("_Z14get_local_sizej", 0),
                    "block_dim_y" => ("_Z14get_local_sizej", 1),
                    "block_dim_z" => ("_Z14get_local_sizej", 2),
                    "grid_dim" | "grid_dim_x" => ("_Z14get_num_groupsj", 0),
                    "grid_dim_y" => ("_Z14get_num_groupsj", 1),
                    "grid_dim_z" => ("_Z14get_num_groupsj", 2),
                    "subgroup_size" => return GVal { reg: "16".into(), ty: GpuScalarTy::I64 },
                    "lane_id" => ("_Z12get_local_idj", 0),
                    _ => return GVal { reg: "0".into(), ty: GpuScalarTy::I64 },
                };
                self.decls
                    .insert(format!("declare spir_func i64 @{sym}(i32)"));
                writeln!(self.body, "  {t} = call spir_func i64 @{sym}(i32 {dim})").unwrap();
                if field == "lane_id" {
                    let t2 = self.fresh();
                    writeln!(self.body, "  {t2} = and i64 {t}, 15").unwrap();
                    return GVal { reg: t2, ty: GpuScalarTy::I64 };
                }
            }
        }
        GVal {
            reg: t,
            ty: GpuScalarTy::I64,
        }
    }

    fn emit_barrier(&mut self) {
        match self.target {
            GpuBackendTarget::Nvptx64 => {
                self.decls
                    .insert("declare void @llvm.nvvm.barrier0()".to_string());
                writeln!(self.body, "  call void @llvm.nvvm.barrier0()").unwrap();
            }
            GpuBackendTarget::Amdgcn => {
                self.decls
                    .insert("declare void @llvm.amdgcn.s.barrier()".to_string());
                writeln!(self.body, "  call void @llvm.amdgcn.s.barrier()").unwrap();
            }
            GpuBackendTarget::Spirv64 => {
                self.decls
                    .insert("declare spir_func void @_Z7barrierj(i32)".to_string());
                writeln!(self.body, "  call spir_func void @_Z7barrierj(i32 1)").unwrap();
            }
            GpuBackendTarget::CpuFallback => {}
        }
    }

    fn coerce(&mut self, v: GVal, target: &GpuScalarTy) -> GVal {
        if v.ty == *target {
            return v;
        }
        let t = self.fresh();
        let src_ll = v.ty.llvm_ty();
        let dst_ll = target.llvm_ty();
        if v.ty.is_int() && target.is_int() {
            let sb = v.ty.int_bits();
            let db = target.int_bits();
            if db > sb {
                let op = if v.ty.is_unsigned() { "zext" } else { "sext" };
                writeln!(self.body, "  {t} = {op} {src_ll} {} to {dst_ll}", v.reg).unwrap();
            } else if db < sb {
                writeln!(self.body, "  {t} = trunc {src_ll} {} to {dst_ll}", v.reg).unwrap();
            } else {
                return GVal {
                    reg: v.reg,
                    ty: target.clone(),
                };
            }
        } else if v.ty.is_float() && target.is_float() {
            let sb = v.ty.byte_size();
            let db = target.byte_size();
            if matches!(
                (&v.ty, target),
                (GpuScalarTy::F16, GpuScalarTy::BF16) | (GpuScalarTy::BF16, GpuScalarTy::F16)
            ) {
                let f32v = self.coerce(v, &GpuScalarTy::F32);
                return self.coerce(f32v, target);
            } else if db > sb {
                writeln!(self.body, "  {t} = fpext {src_ll} {} to {dst_ll}", v.reg).unwrap();
            } else {
                writeln!(self.body, "  {t} = fptrunc {src_ll} {} to {dst_ll}", v.reg).unwrap();
            }
        } else if v.ty.is_int() && target.is_float() {
            let op = if v.ty.is_unsigned() { "uitofp" } else { "sitofp" };
            writeln!(self.body, "  {t} = {op} {src_ll} {} to {dst_ll}", v.reg).unwrap();
        } else if v.ty.is_float() && target.is_int() {
            let op = if target.is_unsigned() { "fptoui" } else { "fptosi" };
            writeln!(self.body, "  {t} = {op} {src_ll} {} to {dst_ll}", v.reg).unwrap();
        } else if v.ty == GpuScalarTy::I1 && target.is_int() {
            writeln!(self.body, "  {t} = zext i1 {} to {dst_ll}", v.reg).unwrap();
        } else if target == &GpuScalarTy::I1 && v.ty.is_int() {
            writeln!(self.body, "  {t} = icmp ne {src_ll} {}, 0", v.reg).unwrap();
        } else {
            return GVal {
                reg: v.reg,
                ty: target.clone(),
            };
        }
        GVal {
            reg: t,
            ty: target.clone(),
        }
    }

    fn emit_float_intrinsic(&mut self, method: &str, base: GVal, args: &[GVal]) -> GVal {
        let fty = if matches!(base.ty, GpuScalarTy::F64) {
            GpuScalarTy::F64
        } else {
            GpuScalarTy::F32
        };
        let x = self.coerce(base, &fty);
        let ll = fty.llvm_ty();
        let suf = if fty == GpuScalarTy::F64 { "f64" } else { "f32" };
        let ff = self.fflags();

        let call1 = |this: &mut Self, intr: &str, arg: &str| -> String {
            this.decls
                .insert(format!("declare {ll} @llvm.{intr}.{suf}({ll})"));
            let r = this.fresh();
            writeln!(this.body, "  {r} = call {ff}{ll} @llvm.{intr}.{suf}({ll} {arg})").unwrap();
            r
        };

        let reg = match method {
            "abs" => call1(self, "fabs", &x.reg),
            "sqrt" => call1(self, "sqrt", &x.reg),
            "rsqrt" => {
                let s = call1(self, "sqrt", &x.reg);
                let r = self.fresh();
                writeln!(self.body, "  {r} = fdiv {ff}{ll} 1.0, {s}").unwrap();
                r
            }
            "exp" => {
                // Self-contained IEEE-754 range-reduced degree-5 polynomial exp(x):
                // Zero external libdevice / OCML / OpenCL libm needed across NVPTX, AMDGCN, SPIR-V, CPU!
                let x32 = self.coerce(x.clone(), &GpuScalarTy::F32);
                let hi_cmp = self.fresh();
                let x_hi = self.fresh();
                let lo_cmp = self.fresh();
                let xc = self.fresh();
                let scaled = self.fresh();
                let shifted = self.fresh();
                let k_f = self.fresh();
                let k_i = self.fresh();
                let kf_back = self.fresh();
                let k_ln2 = self.fresh();
                let r = self.fresh();
                let p5 = self.fresh();
                let p4 = self.fresh();
                let p3 = self.fresh();
                let p2 = self.fresh();
                let p1 = self.fresh();
                let p0 = self.fresh();
                let p_mul1 = self.fresh();
                let p_mul2 = self.fresh();
                let p_mul3 = self.fresh();
                let p_mul4 = self.fresh();
                let p_mul5 = self.fresh();
                let bias = self.fresh();
                let exp_bits = self.fresh();
                let scale_f = self.fresh();
                let res32 = self.fresh();
                self.decls
                    .insert("declare float @llvm.floor.f32(float)".to_string());
                writeln!(self.body, "  {hi_cmp} = fcmp ogt float {}, 88.0", x32.reg).unwrap();
                writeln!(self.body, "  {x_hi} = select i1 {hi_cmp}, float 88.0, float {}", x32.reg).unwrap();
                writeln!(self.body, "  {lo_cmp} = fcmp olt float {x_hi}, -88.0").unwrap();
                writeln!(self.body, "  {xc} = select i1 {lo_cmp}, float -88.0, float {x_hi}").unwrap();
                writeln!(self.body, "  {scaled} = fmul {ff}float {xc}, 0x3FF7154760000000").unwrap(); // log2(e)
                writeln!(self.body, "  {shifted} = fadd {ff}float {scaled}, 0.5").unwrap();
                writeln!(self.body, "  {k_f} = call float @llvm.floor.f32(float {shifted})").unwrap();
                writeln!(self.body, "  {k_i} = fptosi float {k_f} to i32").unwrap();
                writeln!(self.body, "  {kf_back} = sitofp i32 {k_i} to float").unwrap();
                writeln!(self.body, "  {k_ln2} = fmul {ff}float {kf_back}, 0x3FE62E4300000000").unwrap(); // ln(2)
                writeln!(self.body, "  {r} = fsub {ff}float {xc}, {k_ln2}").unwrap();
                // Horner: 1 + r*(1 + r*(0.5 + r*(1/6 + r*(1/24 + r*(1/120)))))
                writeln!(self.body, "  {p_mul5} = fmul {ff}float {r}, 0x3F81111120000000").unwrap(); // 1/120
                writeln!(self.body, "  {p5} = fadd {ff}float {p_mul5}, 0x3FA5555560000000").unwrap(); // + 1/24
                writeln!(self.body, "  {p_mul4} = fmul {ff}float {r}, {p5}").unwrap();
                writeln!(self.body, "  {p4} = fadd {ff}float {p_mul4}, 0x3FC5555560000000").unwrap(); // + 1/6
                writeln!(self.body, "  {p_mul3} = fmul {ff}float {r}, {p4}").unwrap();
                writeln!(self.body, "  {p3} = fadd {ff}float {p_mul3}, 0.5").unwrap();
                writeln!(self.body, "  {p_mul2} = fmul {ff}float {r}, {p3}").unwrap();
                writeln!(self.body, "  {p2} = fadd {ff}float {p_mul2}, 1.0").unwrap();
                writeln!(self.body, "  {p_mul1} = fmul {ff}float {r}, {p2}").unwrap();
                writeln!(self.body, "  {p1} = fadd {ff}float {p_mul1}, 1.0").unwrap();
                writeln!(self.body, "  {bias} = add i32 {k_i}, 127").unwrap();
                writeln!(self.body, "  {exp_bits} = shl i32 {bias}, 23").unwrap();
                writeln!(self.body, "  {scale_f} = bitcast i32 {exp_bits} to float").unwrap();
                writeln!(self.body, "  {p0} = fmul {ff}float {p1}, {scale_f}").unwrap();
                let out_v = self.coerce(
                    GVal {
                        reg: p0,
                        ty: GpuScalarTy::F32,
                    },
                    &fty,
                );
                let _ = res32;
                out_v.reg
            }
            "ln" => call1(self, "log", &x.reg),
            "log2" => call1(self, "log2", &x.reg),
            "sin" => call1(self, "sin", &x.reg),
            "cos" => call1(self, "cos", &x.reg),
            "floor" => call1(self, "floor", &x.reg),
            "ceil" => call1(self, "ceil", &x.reg),
            "round" => call1(self, "round", &x.reg),
            "tanh" => {
                // Stable inline tanh(x) = (1 - exp(-2|x|)) / (1 + exp(-2|x|)) * sign(x)
                // Uses our self-contained inline exp so NVPTX, AMDGCN, SPIR-V, and CPU all need zero libm!
                let abs_x = call1(self, "fabs", &x.reg);
                let neg2 = self.fresh();
                writeln!(self.body, "  {neg2} = fmul {ff}{ll} {abs_x}, -2.0").unwrap();
                let e_val = self.emit_float_intrinsic(
                    "exp",
                    GVal {
                        reg: neg2,
                        ty: fty.clone(),
                    },
                    &[],
                );
                let e = e_val.reg;
                let num = self.fresh();
                let den = self.fresh();
                let mag = self.fresh();
                let is_neg = self.fresh();
                let neg_mag = self.fresh();
                let out = self.fresh();
                writeln!(self.body, "  {num} = fsub {ff}{ll} 1.0, {e}").unwrap();
                writeln!(self.body, "  {den} = fadd {ff}{ll} 1.0, {e}").unwrap();
                writeln!(self.body, "  {mag} = fdiv {ff}{ll} {num}, {den}").unwrap();
                writeln!(self.body, "  {is_neg} = fcmp olt {ll} {}, 0.0", x.reg).unwrap();
                writeln!(self.body, "  {neg_mag} = fneg {ll} {mag}").unwrap();
                writeln!(self.body, "  {out} = select i1 {is_neg}, {ll} {neg_mag}, {ll} {mag}")
                    .unwrap();
                out
            }
            "min" | "max" => {
                let b = args
                    .first()
                    .cloned()
                    .map(|a| self.coerce(a, &fty))
                    .unwrap_or_else(|| GVal {
                        reg: "0.0".into(),
                        ty: fty.clone(),
                    });
                let cmp = self.fresh();
                let sel = self.fresh();
                let pred = if method == "min" { "olt" } else { "ogt" };
                writeln!(self.body, "  {cmp} = fcmp {pred} {ll} {}, {}", x.reg, b.reg).unwrap();
                writeln!(
                    self.body,
                    "  {sel} = select i1 {cmp}, {ll} {}, {ll} {}",
                    x.reg, b.reg
                )
                .unwrap();
                sel
            }
            "fma" => {
                let b = args
                    .first()
                    .cloned()
                    .map(|a| self.coerce(a, &fty))
                    .unwrap_or_else(|| GVal {
                        reg: "1.0".into(),
                        ty: fty.clone(),
                    });
                let c = args
                    .get(1)
                    .cloned()
                    .map(|a| self.coerce(a, &fty))
                    .unwrap_or_else(|| GVal {
                        reg: "0.0".into(),
                        ty: fty.clone(),
                    });
                self.decls
                    .insert(format!("declare {ll} @llvm.fma.{suf}({ll}, {ll}, {ll})"));
                let r = self.fresh();
                writeln!(
                    self.body,
                    "  {r} = call {ff}{ll} @llvm.fma.{suf}({ll} {}, {ll} {}, {ll} {})",
                    x.reg, b.reg, c.reg
                )
                .unwrap();
                r
            }
            "powf" => {
                let e = args
                    .first()
                    .cloned()
                    .map(|a| self.coerce(a, &fty))
                    .unwrap_or_else(|| GVal {
                        reg: "1.0".into(),
                        ty: fty.clone(),
                    });
                self.decls
                    .insert(format!("declare {ll} @llvm.pow.{suf}({ll}, {ll})"));
                let r = self.fresh();
                writeln!(
                    self.body,
                    "  {r} = call {ff}{ll} @llvm.pow.{suf}({ll} {}, {ll} {})",
                    x.reg, e.reg
                )
                .unwrap();
                r
            }
            _ => x.reg,
        };
        GVal { reg, ty: fty }
    }

    fn emit_expr(&mut self, expr: &Expr) -> GVal {
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                let (s, ty) = if let Some(b) = raw.strip_suffix("_u32") {
                    (b, GpuScalarTy::U32)
                } else if let Some(b) = raw.strip_suffix("_i32") {
                    (b, GpuScalarTy::I32)
                } else if let Some(b) = raw.strip_suffix("_u64") {
                    (b, GpuScalarTy::U64)
                } else if let Some(b) = raw.strip_suffix("_u8") {
                    (b, GpuScalarTy::U8)
                } else if let Some(b) = raw.strip_suffix("_f32") {
                    let clean = b.replace('_', "");
                    let val: f64 = clean.parse().unwrap_or(0.0);
                    return GVal {
                        reg: format!("{val:.9e}"),
                        ty: GpuScalarTy::F32,
                    };
                } else if let Some(b) = raw.strip_suffix("_f64") {
                    let clean = b.replace('_', "");
                    let val: f64 = clean.parse().unwrap_or(0.0);
                    return GVal {
                        reg: format!("{val:.17e}"),
                        ty: GpuScalarTy::F64,
                    };
                } else {
                    (raw.as_str(), GpuScalarTy::I64)
                };
                let clean = s.replace('_', "");
                let num: i128 = if let Some(hx) =
                    clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X"))
                {
                    i128::from_str_radix(hx, 16).unwrap_or(0)
                } else {
                    clean.parse().unwrap_or(0)
                };
                GVal {
                    reg: num.to_string(),
                    ty,
                }
            }
            ExprKind::FloatLit(raw) => {
                let (s, ty) = if let Some(b) = raw.strip_suffix("_bf16") {
                    (b, GpuScalarTy::BF16)
                } else if let Some(b) = raw.strip_suffix("_f16") {
                    (b, GpuScalarTy::F16)
                } else if let Some(b) = raw.strip_suffix("_f32") {
                    (b, GpuScalarTy::F32)
                } else if let Some(b) = raw.strip_suffix("_f64") {
                    (b, GpuScalarTy::F64)
                } else {
                    (raw.as_str(), GpuScalarTy::F64)
                };
                let val: f64 = s.replace('_', "").parse().unwrap_or(0.0);
                if matches!(ty, GpuScalarTy::F16 | GpuScalarTy::BF16) {
                    let f32_v = GVal {
                        reg: format!("{:.9e}", val as f32 as f64),
                        ty: GpuScalarTy::F32,
                    };
                    self.coerce(f32_v, &ty)
                } else if ty == GpuScalarTy::F32 {
                    GVal {
                        reg: format!("{:.9e}", val as f32 as f64),
                        ty: GpuScalarTy::F32,
                    }
                } else {
                    GVal {
                        reg: format!("{val:.17e}"),
                        ty: GpuScalarTy::F64,
                    }
                }
            }
            ExprKind::BoolLit(b) => GVal {
                reg: if *b { "true" } else { "false" }.to_string(),
                ty: GpuScalarTy::I1,
            },
            ExprKind::Ident(name) => {
                if let Some((slot, ty)) = self.locals.get(name).cloned() {
                    let t = self.fresh();
                    let ll = ty.llvm_ty();
                    let lap = self.local_as_ptr();
                    writeln!(self.body, "  {t} = load {ll}, {lap} {slot}").unwrap();
                    GVal { reg: t, ty }
                } else {
                    GVal {
                        reg: "0".into(),
                        ty: GpuScalarTy::I64,
                    }
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if let ExprKind::Ident(bname) = &base.kind {
                    if bname == "gpu" && !self.locals.contains_key("gpu") {
                        if field == "barrier!" {
                            self.emit_barrier();
                            return GVal {
                                reg: "0".into(),
                                ty: GpuScalarTy::I64,
                            };
                        }
                        return self.emit_gpu_coord(field);
                    }
                    if let Some(sl) = self.slices.get(bname).cloned() {
                        if matches!(field.as_str(), "len" | "size") {
                            return GVal {
                                reg: sl.len_reg,
                                ty: GpuScalarTy::I64,
                            };
                        }
                    }
                }
                let bv = self.emit_expr(base);
                match field.as_str() {
                    "to_f32" => self.coerce(bv, &GpuScalarTy::F32),
                    "to_f64" => self.coerce(bv, &GpuScalarTy::F64),
                    "to_f16" => self.coerce(bv, &GpuScalarTy::F16),
                    "to_bf16" => self.coerce(bv, &GpuScalarTy::BF16),
                    "to_i64" | "to_int" => self.coerce(bv, &GpuScalarTy::I64),
                    "to_u64" | "to_size" => self.coerce(bv, &GpuScalarTy::U64),
                    "to_i32" => self.coerce(bv, &GpuScalarTy::I32),
                    "to_u32" => self.coerce(bv, &GpuScalarTy::U32),
                    "to_bits" => match bv.ty {
                        GpuScalarTy::F32 => {
                            let t = self.fresh();
                            writeln!(self.body, "  {t} = bitcast float {} to i32", bv.reg).unwrap();
                            GVal {
                                reg: t,
                                ty: GpuScalarTy::U32,
                            }
                        }
                        GpuScalarTy::F64 => {
                            let t = self.fresh();
                            writeln!(self.body, "  {t} = bitcast double {} to i64", bv.reg).unwrap();
                            GVal {
                                reg: t,
                                ty: GpuScalarTy::U64,
                            }
                        }
                        _ => bv,
                    },
                    "abs" | "sqrt" | "rsqrt" | "exp" | "ln" | "log2" | "sin" | "cos" | "tanh"
                    | "floor" | "ceil" | "round" => self.emit_float_intrinsic(field, bv, &[]),
                    _ => bv,
                }
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if let ExprKind::Ident(bname) = &base.kind {
                        if bname == "gpu" && !self.locals.contains_key("gpu") {
                            if field == "barrier!" {
                                self.emit_barrier();
                                return GVal {
                                    reg: "0".into(),
                                    ty: GpuScalarTy::I64,
                                };
                            }
                            return self.emit_gpu_coord(field);
                        }
                    }
                    let bv = self.emit_expr(base);
                    let avals: Vec<GVal> = args.iter().map(|a| self.emit_expr(&a.value)).collect();
                    return self.emit_float_intrinsic(field, bv, &avals);
                }
                GVal {
                    reg: "0".into(),
                    ty: GpuScalarTy::I64,
                }
            }
            ExprKind::Index { base, index } => {
                if let ExprKind::Ident(bname) = &base.kind {
                    if let Some(sl) = self.slices.get(bname).cloned() {
                        let iv = self.emit_expr(index);
                        let i64v = self.coerce(iv, &GpuScalarTy::I64);
                        let gep = self.fresh();
                        let val = self.fresh();
                        let ell = sl.elem.llvm_ty();
                        writeln!(
                            self.body,
                            "  {gep} = getelementptr inbounds {ell}, {} {}, i64 {}",
                            sl.addrspace, sl.ptr_reg, i64v.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body,
                            "  {val} = load {ell}, {} {gep}",
                            sl.addrspace
                        )
                        .unwrap();
                        return GVal {
                            reg: val,
                            ty: sl.elem,
                        };
                    }
                }
                GVal {
                    reg: "0".into(),
                    ty: GpuScalarTy::I64,
                }
            }
            ExprKind::Unary { op, expr: inner } => {
                let v = self.emit_expr(inner);
                let t = self.fresh();
                match op {
                    UnaryOp::Neg => {
                        if v.ty.is_float() {
                            let ll = v.ty.llvm_ty();
                            writeln!(self.body, "  {t} = fneg {ll} {}", v.reg).unwrap();
                        } else {
                            let ll = v.ty.llvm_ty();
                            writeln!(self.body, "  {t} = sub {ll} 0, {}", v.reg).unwrap();
                        }
                        GVal { reg: t, ty: v.ty }
                    }
                    UnaryOp::Not => {
                        let b = self.coerce(v, &GpuScalarTy::I1);
                        writeln!(self.body, "  {t} = xor i1 {}, true", b.reg).unwrap();
                        GVal {
                            reg: t,
                            ty: GpuScalarTy::I1,
                        }
                    }
                    _ => v,
                }
            }
            ExprKind::Binary { op, left, right } => {
                let lv = self.emit_expr(left);
                let rv = self.emit_expr(right);
                self.emit_binop(*op, lv, rv)
            }
            ExprKind::FastMathBlock { body } | ExprKind::SaturatingBlock { body } => {
                let prev = self.fast_math;
                if matches!(expr.kind, ExprKind::FastMathBlock { .. }) {
                    self.fast_math = true;
                }
                let mut last = GVal {
                    reg: "0".into(),
                    ty: GpuScalarTy::I64,
                };
                for (i, s) in body.iter().enumerate() {
                    if i + 1 == body.len() {
                        if let StmtKind::Expr(e) = &s.kind {
                            last = self.emit_expr(e);
                            continue;
                        }
                    }
                    self.emit_stmt(s);
                }
                self.fast_math = prev;
                last
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => self.emit_if(cond, then_branch, elsifs, else_branch.as_deref()),
            _ => GVal {
                reg: "0".into(),
                ty: GpuScalarTy::I64,
            },
        }
    }

    fn emit_binop(&mut self, op: BinOp, lv: GVal, rv: GVal) -> GVal {
        let common = if lv.ty.is_float() || rv.ty.is_float() {
            if lv.ty == GpuScalarTy::F64 || rv.ty == GpuScalarTy::F64 {
                GpuScalarTy::F64
            } else if lv.ty == GpuScalarTy::F32 || rv.ty == GpuScalarTy::F32 {
                GpuScalarTy::F32
            } else {
                lv.ty.clone()
            }
        } else if matches!(op, BinOp::And | BinOp::Or) {
            GpuScalarTy::I1
        } else if lv.ty.int_bits() >= rv.ty.int_bits() {
            lv.ty.clone()
        } else {
            rv.ty.clone()
        };

        let l = self.coerce(lv, &common);
        let r = self.coerce(rv, &common);
        let t = self.fresh();
        let ll = common.llvm_ty();
        let ff = self.fflags();

        if common.is_float() {
            match op {
                BinOp::Add => {
                    writeln!(self.body, "  {t} = fadd {ff}{ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::Sub => {
                    writeln!(self.body, "  {t} = fsub {ff}{ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::Mul => {
                    writeln!(self.body, "  {t} = fmul {ff}{ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::Div => {
                    writeln!(self.body, "  {t} = fdiv {ff}{ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    let pred = match op {
                        BinOp::Eq => "oeq",
                        BinOp::Ne => "one",
                        BinOp::Lt => "olt",
                        BinOp::Le => "ole",
                        BinOp::Gt => "ogt",
                        BinOp::Ge => "oge",
                        _ => "oeq",
                    };
                    writeln!(self.body, "  {t} = fcmp {pred} {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal {
                        reg: t,
                        ty: GpuScalarTy::I1,
                    }
                }
                _ => l,
            }
        } else {
            let uns = common.is_unsigned();
            match op {
                BinOp::Add => {
                    writeln!(self.body, "  {t} = add {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::Sub => {
                    writeln!(self.body, "  {t} = sub {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::Mul => {
                    writeln!(self.body, "  {t} = mul {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::Div => {
                    let instr = if uns { "udiv" } else { "sdiv" };
                    writeln!(self.body, "  {t} = {instr} {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::Rem => {
                    let instr = if uns { "urem" } else { "srem" };
                    writeln!(self.body, "  {t} = {instr} {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::BitAnd | BinOp::And => {
                    writeln!(self.body, "  {t} = and {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::BitOr | BinOp::Or => {
                    writeln!(self.body, "  {t} = or {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::BitXor => {
                    writeln!(self.body, "  {t} = xor {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::Shl => {
                    writeln!(self.body, "  {t} = shl {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::Shr => {
                    let instr = if uns { "lshr" } else { "ashr" };
                    writeln!(self.body, "  {t} = {instr} {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal { reg: t, ty: common }
                }
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    let pred = match (op, uns) {
                        (BinOp::Eq, _) => "eq",
                        (BinOp::Ne, _) => "ne",
                        (BinOp::Lt, true) => "ult",
                        (BinOp::Lt, false) => "slt",
                        (BinOp::Le, true) => "ule",
                        (BinOp::Le, false) => "sle",
                        (BinOp::Gt, true) => "ugt",
                        (BinOp::Gt, false) => "sgt",
                        (BinOp::Ge, true) => "uge",
                        (BinOp::Ge, false) => "sge",
                        _ => "eq",
                    };
                    writeln!(self.body, "  {t} = icmp {pred} {ll} {}, {}", l.reg, r.reg).unwrap();
                    GVal {
                        reg: t,
                        ty: GpuScalarTy::I1,
                    }
                }
                _ => l,
            }
        }
    }

    fn emit_if(
        &mut self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
    ) -> GVal {
        let cexpr = match cond {
            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => e,
        };
        let cv = self.emit_expr(cexpr);
        let c1 = self.coerce(cv, &GpuScalarTy::I1);
        let then_lbl = self.fresh_lbl("gpu_then");
        let else_lbl = self.fresh_lbl("gpu_else");
        let merge_lbl = self.fresh_lbl("gpu_merge");
        writeln!(
            self.body,
            "  br i1 {}, label %{then_lbl}, label %{else_lbl}",
            c1.reg
        )
        .unwrap();

        // Simple value-returning ternary support when both branches end in an expr
        let then_tail_expr = then_branch.last().and_then(|s| match &s.kind {
            StmtKind::Expr(e) => Some(e),
            _ => None,
        });
        let else_tail_expr = if elsifs.is_empty() {
            else_branch.and_then(|eb| {
                eb.last().and_then(|s| match &s.kind {
                    StmtKind::Expr(e) => Some(e),
                    _ => None,
                })
            })
        } else {
            None
        };

        writeln!(self.body, "{then_lbl}:").unwrap();
        self.terminated = false;
        let mut then_val: Option<GVal> = None;
        for (i, s) in then_branch.iter().enumerate() {
            if self.terminated {
                break;
            }
            if i + 1 == then_branch.len() && then_tail_expr.is_some() && else_tail_expr.is_some() {
                if let StmtKind::Expr(e) = &s.kind {
                    then_val = Some(self.emit_expr(e));
                    continue;
                }
            }
            self.emit_stmt(s);
        }
        let then_end_lbl = if !self.terminated {
            writeln!(self.body, "  br label %{merge_lbl}").unwrap();
            Some(then_lbl.clone())
        } else {
            None
        };

        writeln!(self.body, "{else_lbl}:").unwrap();
        self.terminated = false;
        let mut else_val: Option<GVal> = None;
        if let Some((ec, eb)) = elsifs.first() {
            let _ = self.emit_if(ec, eb, &elsifs[1..], else_branch);
        } else if let Some(eb) = else_branch {
            for (i, s) in eb.iter().enumerate() {
                if self.terminated {
                    break;
                }
                if i + 1 == eb.len() && then_tail_expr.is_some() && else_tail_expr.is_some() {
                    if let StmtKind::Expr(e) = &s.kind {
                        else_val = Some(self.emit_expr(e));
                        continue;
                    }
                }
                self.emit_stmt(s);
            }
        }
        let else_end_lbl = if !self.terminated {
            writeln!(self.body, "  br label %{merge_lbl}").unwrap();
            Some(else_lbl.clone())
        } else {
            None
        };

        writeln!(self.body, "{merge_lbl}:").unwrap();
        self.terminated = false;
        if let (Some(tv), Some(ev), Some(tl), Some(el)) =
            (then_val, else_val, then_end_lbl, else_end_lbl)
        {
            if tv.ty == ev.ty {
                let phi = self.fresh();
                let ll = tv.ty.llvm_ty();
                writeln!(
                    self.body,
                    "  {phi} = phi {ll} [ {}, %{tl} ], [ {}, %{el} ]",
                    tv.reg, ev.reg
                )
                .unwrap();
                return GVal { reg: phi, ty: tv.ty };
            }
        }
        GVal {
            reg: "0".into(),
            ty: GpuScalarTy::I64,
        }
    }

    fn emit_return_unit(&mut self) {
        if self.target == GpuBackendTarget::CpuFallback {
            writeln!(self.body, "  br label %__cpu_thread_done").unwrap();
        } else {
            writeln!(self.body, "  ret void").unwrap();
        }
        self.terminated = true;
    }

    fn emit_stmt(&mut self, stmt: &Stmt) {
        if self.terminated {
            return;
        }
        match &stmt.kind {
            StmtKind::Return { guard, .. } => {
                if let Some(g) = guard {
                    let gexpr = match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => e,
                    };
                    let gv = self.emit_expr(gexpr);
                    let mut c1 = self.coerce(gv, &GpuScalarTy::I1);
                    if matches!(g, PostfixGuard::Unless(_)) {
                        let inv = self.fresh();
                        writeln!(self.body, "  {inv} = xor i1 {}, true", c1.reg).unwrap();
                        c1 = GVal {
                            reg: inv,
                            ty: GpuScalarTy::I1,
                        };
                    }
                    let ret_lbl = self.fresh_lbl("gpu_ret");
                    let cont_lbl = self.fresh_lbl("gpu_cont");
                    writeln!(
                        self.body,
                        "  br i1 {}, label %{ret_lbl}, label %{cont_lbl}",
                        c1.reg
                    )
                    .unwrap();
                    writeln!(self.body, "{ret_lbl}:").unwrap();
                    self.emit_return_unit();
                    writeln!(self.body, "{cont_lbl}:").unwrap();
                    self.terminated = false;
                } else {
                    self.emit_return_unit();
                }
            }
            StmtKind::TypedLet { name, ty, value } => {
                let target_ty = resolve_gpu_scalar(ty).unwrap_or(GpuScalarTy::I64);
                let v = self.emit_expr(value);
                let cv = self.coerce(v, &target_ty);
                self.store_local(name, cv);
            }
            StmtKind::Assign { target, op, value } => match target {
                AssignTarget::Expr(Expr {
                    kind: ExprKind::Ident(name),
                    ..
                }) => {
                    let rv = self.emit_expr(value);
                    if *op == AssignOp::Assign {
                        if let Some((slot, existing_ty)) = self.locals.get(name).cloned() {
                            let cv = self.coerce(rv, &existing_ty);
                            let ll = existing_ty.llvm_ty();
                            let lap = self.local_as_ptr();
                            writeln!(self.body, "  store {ll} {}, {lap} {slot}", cv.reg).unwrap();
                        } else {
                            self.store_local(name, rv);
                        }
                    } else if let Some((slot, existing_ty)) = self.locals.get(name).cloned() {
                        let cur_r = self.fresh();
                        let ll = existing_ty.llvm_ty();
                        let lap = self.local_as_ptr();
                        writeln!(self.body, "  {cur_r} = load {ll}, {lap} {slot}").unwrap();
                        let bop = match op {
                            AssignOp::AddAssign => BinOp::Add,
                            AssignOp::SubAssign => BinOp::Sub,
                            AssignOp::MulAssign => BinOp::Mul,
                            AssignOp::DivAssign => BinOp::Div,
                            _ => BinOp::Add,
                        };
                        let res = self.emit_binop(
                            bop,
                            GVal {
                                reg: cur_r,
                                ty: existing_ty.clone(),
                            },
                            rv,
                        );
                        let cv = self.coerce(res, &existing_ty);
                        writeln!(self.body, "  store {ll} {}, {lap} {slot}", cv.reg).unwrap();
                    }
                }
                AssignTarget::Expr(Expr {
                    kind: ExprKind::Index { base, index },
                    ..
                }) => {
                    if let ExprKind::Ident(bname) = &base.kind {
                        if let Some(sl) = self.slices.get(bname).cloned() {
                            let iv = self.emit_expr(index);
                            let i64v = self.coerce(iv, &GpuScalarTy::I64);
                            let rv = self.emit_expr(value);
                            let gep = self.fresh();
                            let ell = sl.elem.llvm_ty();
                            writeln!(
                                self.body,
                                "  {gep} = getelementptr inbounds {ell}, {} {}, i64 {}",
                                sl.addrspace, sl.ptr_reg, i64v.reg
                            )
                            .unwrap();
                            let final_val = if *op == AssignOp::Assign {
                                self.coerce(rv, &sl.elem)
                            } else {
                                let cur = self.fresh();
                                writeln!(self.body, "  {cur} = load {ell}, {} {gep}", sl.addrspace)
                                    .unwrap();
                                let bop = match op {
                                    AssignOp::AddAssign => BinOp::Add,
                                    AssignOp::SubAssign => BinOp::Sub,
                                    AssignOp::MulAssign => BinOp::Mul,
                                    AssignOp::DivAssign => BinOp::Div,
                                    _ => BinOp::Add,
                                };
                                let res = self.emit_binop(
                                    bop,
                                    GVal {
                                        reg: cur,
                                        ty: sl.elem.clone(),
                                    },
                                    rv,
                                );
                                self.coerce(res, &sl.elem)
                            };
                            writeln!(
                                self.body,
                                "  store {ell} {}, {} {gep}",
                                final_val.reg, sl.addrspace
                            )
                            .unwrap();
                        }
                    }
                }
                _ => {}
            },
            StmtKind::While { cond, body, .. } => {
                let cond_lbl = self.fresh_lbl("gpu_wcond");
                let body_lbl = self.fresh_lbl("gpu_wbody");
                let exit_lbl = self.fresh_lbl("gpu_wexit");
                writeln!(self.body, "  br label %{cond_lbl}").unwrap();
                writeln!(self.body, "{cond_lbl}:").unwrap();
                self.terminated = false;
                let cv = self.emit_expr(cond);
                let c1 = self.coerce(cv, &GpuScalarTy::I1);
                writeln!(
                    self.body,
                    "  br i1 {}, label %{body_lbl}, label %{exit_lbl}",
                    c1.reg
                )
                .unwrap();
                writeln!(self.body, "{body_lbl}:").unwrap();
                self.terminated = false;
                for s in body {
                    self.emit_stmt(s);
                }
                if !self.terminated {
                    writeln!(self.body, "  br label %{cond_lbl}").unwrap();
                }
                writeln!(self.body, "{exit_lbl}:").unwrap();
                self.terminated = false;
            }
            StmtKind::For { pattern, iter, body } => {
                if let (
                    Pattern::Ident(var),
                    ExprKind::Range {
                        start: Some(st_e),
                        end: Some(en_e),
                        inclusive,
                    },
                ) = (pattern, &iter.kind)
                {
                    let sv = self.emit_expr(st_e);
                    let s64 = self.coerce(sv, &GpuScalarTy::I64);
                    let ev = self.emit_expr(en_e);
                    let e64 = self.coerce(ev, &GpuScalarTy::I64);
                    self.store_local(var, s64);
                    let (slot, _) = self.locals.get(var).cloned().unwrap();
                    let cond_lbl = self.fresh_lbl("gpu_fcond");
                    let body_lbl = self.fresh_lbl("gpu_fbody");
                    let exit_lbl = self.fresh_lbl("gpu_fexit");
                    writeln!(self.body, "  br label %{cond_lbl}").unwrap();
                    writeln!(self.body, "{cond_lbl}:").unwrap();
                    let lap = self.local_as_ptr();
                    let cur = self.fresh();
                    let cmp = self.fresh();
                    let pred = if *inclusive { "sle" } else { "slt" };
                    writeln!(self.body, "  {cur} = load i64, {lap} {slot}").unwrap();
                    writeln!(self.body, "  {cmp} = icmp {pred} i64 {cur}, {}", e64.reg).unwrap();
                    writeln!(
                        self.body,
                        "  br i1 {cmp}, label %{body_lbl}, label %{exit_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body, "{body_lbl}:").unwrap();
                    self.terminated = false;
                    for s in body {
                        self.emit_stmt(s);
                    }
                    if !self.terminated {
                        let cur2 = self.fresh();
                        let nxt = self.fresh();
                        writeln!(self.body, "  {cur2} = load i64, {lap} {slot}").unwrap();
                        writeln!(self.body, "  {nxt} = add i64 {cur2}, 1").unwrap();
                        writeln!(self.body, "  store i64 {nxt}, {lap} {slot}").unwrap();
                        writeln!(self.body, "  br label %{cond_lbl}").unwrap();
                    }
                    writeln!(self.body, "{exit_lbl}:").unwrap();
                    self.terminated = false;
                }
            }
            StmtKind::Expr(e) => {
                let _ = self.emit_expr(e);
            }
            _ => {}
        }
    }

    fn store_local(&mut self, name: &str, v: GVal) {
        let ll = v.ty.llvm_ty();
        let lap = self.local_as_ptr();
        if let Some((slot, existing_ty)) = self.locals.get(name).cloned() {
            if existing_ty == v.ty {
                writeln!(self.body, "  store {ll} {}, {lap} {slot}", v.reg).unwrap();
                return;
            }
        }
        let slot = self.fresh();
        let asuf = self.alloca_suffix();
        writeln!(self.body, "  {slot} = alloca {ll}{asuf}").unwrap();
        writeln!(self.body, "  store {ll} {}, {lap} {slot}", v.reg).unwrap();
        self.locals.insert(name.to_string(), (slot, v.ty));
    }

    fn emit_kernel_module(
        mut self,
        kernel_name: &str,
        params: &[GpuKernelParam],
        body_stmts: &[Stmt],
    ) -> String {
        let mut out = String::new();
        match self.target {
            GpuBackendTarget::Nvptx64 => {
                writeln!(out, "; Demantoid GPU Kernel IR (NVIDIA PTX64 / CUDA Driver API)")
                    .unwrap();
                writeln!(
                    out,
                    "target datalayout = \"e-i64:64-i128:128-v16:16-v32:32-n16:32:64\""
                )
                .unwrap();
                writeln!(out, "target triple = \"nvptx64-nvidia-cuda\"\n").unwrap();
            }
            GpuBackendTarget::Amdgcn => {
                writeln!(out, "; Demantoid GPU Kernel IR (AMD AMDGCN / ROCm)").unwrap();
                writeln!(out, "target triple = \"amdgcn-amd-amdhsa\"\n").unwrap();
            }
            GpuBackendTarget::Spirv64 => {
                writeln!(
                    out,
                    "; Demantoid GPU Kernel IR (Intel Level Zero / SPIR-V 64)"
                )
                .unwrap();
                writeln!(out, "target triple = \"spirv64-unknown-unknown\"\n").unwrap();
            }
            GpuBackendTarget::CpuFallback => {}
        }

        let pas = self.ptr_as();
        let mut sig_parts = Vec::new();
        for p in params {
            match &p.kind {
                GpuParamKind::Slice { elem, is_mut } => {
                    let attr = if *is_mut { "noalias" } else { "readonly" };
                    let preg = format!("%p_{}_ptr", p.name);
                    let lreg = format!("%p_{}_len", p.name);
                    sig_parts.push(format!("{pas} {attr} {preg}"));
                    sig_parts.push(format!("i64 {lreg}"));
                    self.slices.insert(
                        p.name.clone(),
                        GSliceVar {
                            ptr_reg: preg,
                            len_reg: lreg,
                            elem: elem.clone(),
                            addrspace: pas,
                        },
                    );
                }
                GpuParamKind::Scalar(sty) => {
                    let preg = format!("%p_{}", p.name);
                    sig_parts.push(format!("{} {preg}", sty.llvm_ty()));
                }
            }
        }

        // Initialize scalar params into local allocas
        let lap = self.local_as_ptr();
        let asuf = self.alloca_suffix();
        for p in params {
            if let GpuParamKind::Scalar(sty) = &p.kind {
                let slot = self.fresh();
                let ll = sty.llvm_ty();
                writeln!(self.body, "  {slot} = alloca {ll}{asuf}").unwrap();
                writeln!(self.body, "  store {ll} %p_{}, {lap} {slot}", p.name).unwrap();
                self.locals.insert(p.name.clone(), (slot, sty.clone()));
            }
        }

        for s in body_stmts {
            self.emit_stmt(s);
        }
        if !self.terminated {
            if self.target == GpuBackendTarget::CpuFallback {
                writeln!(self.body, "  br label %__cpu_thread_done").unwrap();
            } else {
                writeln!(self.body, "  ret void").unwrap();
            }
        }

        if self.target == GpuBackendTarget::CpuFallback {
            return self.wrap_cpu_fallback(kernel_name, params);
        }

        for d in &self.decls {
            writeln!(out, "{d}").unwrap();
        }
        if !self.decls.is_empty() {
            writeln!(out).unwrap();
        }

        let cc = match self.target {
            GpuBackendTarget::Nvptx64 => "ptx_kernel",
            GpuBackendTarget::Amdgcn => "amdgpu_kernel",
            GpuBackendTarget::Spirv64 => "spir_kernel",
            GpuBackendTarget::CpuFallback => "",
        };
        writeln!(
            out,
            "define {cc} void @{kernel_name}({}) {{",
            sig_parts.join(", ")
        )
        .unwrap();
        writeln!(out, "entry:").unwrap();
        out.push_str(&self.body);
        writeln!(out, "}}").unwrap();
        out
    }

    fn wrap_cpu_fallback(&self, kernel_name: &str, params: &[GpuKernelParam]) -> String {
        let mut out = String::new();
        writeln!(
            out,
            "define internal void @__dm_gpu_cpu_{kernel_name}(i32 %gx, i32 %gy, i32 %gz, i32 %bx, i32 %by, i32 %bz, ptr %params) {{"
        )
        .unwrap();
        writeln!(out, "entry:").unwrap();
        writeln!(out, "  %__gpu_gdim_x = zext i32 %gx to i64").unwrap();
        writeln!(out, "  %__gpu_gdim_y = zext i32 %gy to i64").unwrap();
        writeln!(out, "  %__gpu_gdim_z = zext i32 %gz to i64").unwrap();
        writeln!(out, "  %__gpu_bdim_x = zext i32 %bx to i64").unwrap();
        writeln!(out, "  %__gpu_bdim_y = zext i32 %by to i64").unwrap();
        writeln!(out, "  %__gpu_bdim_z = zext i32 %bz to i64").unwrap();

        // Unpack void** kernel_params matching CUDA/HIP/LevelZero ABI
        let mut arg_idx = 0usize;
        for p in params {
            match &p.kind {
                GpuParamKind::Slice { .. } => {
                    writeln!(
                        out,
                        "  %pp_{arg_idx} = getelementptr ptr, ptr %params, i64 {arg_idx}"
                    )
                    .unwrap();
                    writeln!(out, "  %pa_{arg_idx} = load ptr, ptr %pp_{arg_idx}").unwrap();
                    writeln!(
                        out,
                        "  %p_{}_ptr = load ptr, ptr %pa_{arg_idx}",
                        p.name
                    )
                    .unwrap();
                    arg_idx += 1;
                    writeln!(
                        out,
                        "  %pp_{arg_idx} = getelementptr ptr, ptr %params, i64 {arg_idx}"
                    )
                    .unwrap();
                    writeln!(out, "  %pa_{arg_idx} = load ptr, ptr %pp_{arg_idx}").unwrap();
                    writeln!(
                        out,
                        "  %p_{}_len = load i64, ptr %pa_{arg_idx}",
                        p.name
                    )
                    .unwrap();
                    arg_idx += 1;
                }
                GpuParamKind::Scalar(sty) => {
                    let ll = sty.llvm_ty();
                    writeln!(
                        out,
                        "  %pp_{arg_idx} = getelementptr ptr, ptr %params, i64 {arg_idx}"
                    )
                    .unwrap();
                    writeln!(out, "  %pa_{arg_idx} = load ptr, ptr %pp_{arg_idx}").unwrap();
                    writeln!(out, "  %p_{} = load {ll}, ptr %pa_{arg_idx}", p.name).unwrap();
                    arg_idx += 1;
                }
            }
        }

        // 2D/1D grid × block host fallback loop
        writeln!(out, "  %__bid_x_slot = alloca i64").unwrap();
        writeln!(out, "  %__tid_x_slot = alloca i64").unwrap();
        writeln!(out, "  %__gpu_bid_y = add i64 0, 0").unwrap();
        writeln!(out, "  %__gpu_bid_z = add i64 0, 0").unwrap();
        writeln!(out, "  %__gpu_tid_y = add i64 0, 0").unwrap();
        writeln!(out, "  %__gpu_tid_z = add i64 0, 0").unwrap();
        writeln!(out, "  %__gpu_gid_y = add i64 0, 0").unwrap();
        writeln!(out, "  %__gpu_gid_z = add i64 0, 0").unwrap();
        writeln!(out, "  store i64 0, ptr %__bid_x_slot").unwrap();
        writeln!(out, "  br label %__cpu_bcond").unwrap();

        writeln!(out, "__cpu_bcond:").unwrap();
        writeln!(out, "  %__gpu_bid_x = load i64, ptr %__bid_x_slot").unwrap();
        writeln!(out, "  %__bcmp = icmp slt i64 %__gpu_bid_x, %__gpu_gdim_x").unwrap();
        writeln!(out, "  br i1 %__bcmp, label %__cpu_bbody, label %__cpu_done").unwrap();

        writeln!(out, "__cpu_bbody:").unwrap();
        writeln!(out, "  store i64 0, ptr %__tid_x_slot").unwrap();
        writeln!(out, "  br label %__cpu_tcond").unwrap();

        writeln!(out, "__cpu_tcond:").unwrap();
        writeln!(out, "  %__gpu_tid_x = load i64, ptr %__tid_x_slot").unwrap();
        writeln!(out, "  %__tcmp = icmp slt i64 %__gpu_tid_x, %__gpu_bdim_x").unwrap();
        writeln!(out, "  br i1 %__tcmp, label %__cpu_tbody, label %__cpu_bnext").unwrap();

        writeln!(out, "__cpu_tbody:").unwrap();
        writeln!(out, "  %__gid_mul = mul i64 %__gpu_bid_x, %__gpu_bdim_x").unwrap();
        writeln!(out, "  %__gpu_gid_x = add i64 %__gid_mul, %__gpu_tid_x").unwrap();
        out.push_str(&self.body);

        writeln!(out, "__cpu_thread_done:").unwrap();
        writeln!(out, "  %__t_cur = load i64, ptr %__tid_x_slot").unwrap();
        writeln!(out, "  %__t_nxt = add i64 %__t_cur, 1").unwrap();
        writeln!(out, "  store i64 %__t_nxt, ptr %__tid_x_slot").unwrap();
        writeln!(out, "  br label %__cpu_tcond").unwrap();

        writeln!(out, "__cpu_bnext:").unwrap();
        writeln!(out, "  %__b_cur = load i64, ptr %__bid_x_slot").unwrap();
        writeln!(out, "  %__b_nxt = add i64 %__b_cur, 1").unwrap();
        writeln!(out, "  store i64 %__b_nxt, ptr %__bid_x_slot").unwrap();
        writeln!(out, "  br label %__cpu_bcond").unwrap();

        writeln!(out, "__cpu_done:").unwrap();
        writeln!(out, "  ret void").unwrap();
        writeln!(out, "}}").unwrap();
        out
    }
}

fn compile_ir_with_llc(ir: &str, march: &str, mcpu: Option<&str>, filetype: &str) -> Vec<u8> {
    let seq = GPU_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("dm_gpu_{pid}_{seq}"));
    if std::fs::create_dir_all(&dir).is_err() {
        return Vec::new();
    }
    let in_path = dir.join("kernel.ll");
    let out_path = dir.join(if filetype == "obj" { "kernel.o" } else { "kernel.s" });
    if std::fs::write(&in_path, ir).is_err() {
        let _ = std::fs::remove_dir_all(&dir);
        return Vec::new();
    }
    let mut cmd = Command::new("llc");
    cmd.arg(format!("-march={march}"))
        .arg(format!("-filetype={filetype}"))
        .arg("-O3")
        .arg(&in_path)
        .arg("-o")
        .arg(&out_path);
    if let Some(cpu) = mcpu {
        cmd.arg(format!("-mcpu={cpu}"));
    }
    let bytes = match cmd.output() {
        Ok(o) if o.status.success() => std::fs::read(&out_path).unwrap_or_default(),
        _ => Vec::new(),
    };
    let _ = std::fs::remove_dir_all(&dir);
    bytes
}

pub fn compile_gpu_kernel(f: &FnDecl) -> Option<CompiledGpuKernel> {
    if !is_launchable_gpu_kernel(f) {
        return None;
    }
    let params: Vec<GpuKernelParam> = f.params.iter().filter_map(resolve_gpu_param).collect();
    let body_stmts: Vec<Stmt> = match f.body.as_ref()? {
        FnBody::Block(stmts) => stmts.clone(),
        FnBody::Expr(e) => vec![Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Expr(e.clone()),
            span: e.span,
        }],
    };

    let nvptx_ir = GpuEmitter::new(GpuBackendTarget::Nvptx64)
        .emit_kernel_module(&f.name, &params, &body_stmts);
    let amdgcn_ir = GpuEmitter::new(GpuBackendTarget::Amdgcn)
        .emit_kernel_module(&f.name, &params, &body_stmts);
    let spirv_ir = GpuEmitter::new(GpuBackendTarget::Spirv64)
        .emit_kernel_module(&f.name, &params, &body_stmts);
    let cpu_fallback_ir = GpuEmitter::new(GpuBackendTarget::CpuFallback)
        .emit_kernel_module(&f.name, &params, &body_stmts);

    // Compile PTX (NVIDIA) and SPIR-V (Intel Level Zero) via LLVM 23 `llc` (zero vendor SDKs!).
    // AMDGCN assembly/object is also supported when `lld` / ROCm is targeted.
    let ptx_bytes = compile_ir_with_llc(&nvptx_ir, "nvptx64", Some("sm_80"), "asm");
    let spv_bytes = compile_ir_with_llc(&spirv_ir, "spirv64", None, "obj");
    let hsaco_bytes = Vec::new(); // Emitted on-demand for AMDGCN ELF link

    Some(CompiledGpuKernel {
        name: f.name.clone(),
        params,
        nvptx_ir,
        amdgcn_ir,
        spirv_ir,
        ptx_bytes,
        hsaco_bytes,
        spv_bytes,
        cpu_fallback_ir,
    })
}

pub fn format_llvm_byte_global(sym: &str, bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return format!("@{sym} = private unnamed_addr constant [1 x i8] c\"\\00\"\n");
    }
    let mut esc = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        if (0x20..=0x7E).contains(&b) && b != b'"' && b != b'\\' {
            esc.push(b as char);
        } else {
            write!(esc, "\\{b:02X}").unwrap();
        }
    }
    format!(
        "@{sym} = private unnamed_addr constant [{} x i8] c\"{esc}\"\n",
        bytes.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use demantoid_typeck::check_str;

    #[test]
    fn compiles_single_kernel_to_nvptx_amdgcn_spirv_and_cpu() {
        let src = r#"
module GpuTest

gpu kernel def saxpy(
  a: Float32,
  x: GpuSlice[Float32],
  mut y: GpuSlice[Float32],
  n: Int64
)
  i = gpu.id
  return if i >= n
  fast_math do
    y[i] = a * x[i] + y[i]
  end
end
"#;
        let checked = check_str(src).expect("typecheck GPU kernel");
        let prog = &checked.program;
        let f = prog
            .items
            .iter()
            .find_map(|it| match &it.kind {
                ItemKind::Fn(f) => Some(f),
                _ => None,
            })
            .expect("fn");
        let compiled = compile_gpu_kernel(f).expect("compile GPU kernel");
        assert!(compiled.nvptx_ir.contains("define ptx_kernel void @saxpy"));
        assert!(compiled.amdgcn_ir.contains("define amdgpu_kernel void @saxpy"));
        assert!(compiled.spirv_ir.contains("define spir_kernel void @saxpy"));
        assert!(compiled.cpu_fallback_ir.contains("@__dm_gpu_cpu_saxpy"));

        // Real LLVM 23 PTX compilation check!
        let ptx_str = String::from_utf8_lossy(&compiled.ptx_bytes);
        assert!(
            ptx_str.contains(".visible .entry saxpy"),
            "Expected real PTX entry point, got:\n{ptx_str}"
        );
        // Real LLVM 23 SPIR-V binary magic number (0x07230203 little-endian) check!
        assert!(
            compiled.spv_bytes.len() >= 20
                && compiled.spv_bytes[0..4] == [0x03, 0x02, 0x23, 0x07],
            "Expected valid SPIR-V magic header, got {} bytes",
            compiled.spv_bytes.len()
        );
        // Real LLVM 23 AMDGCN assembly check!
        let amd_asm = compile_ir_with_llc(&compiled.amdgcn_ir, "amdgcn", Some("gfx1100"), "asm");
        let amd_str = String::from_utf8_lossy(&amd_asm);
        assert!(
            amd_str.contains("saxpy:") && amd_str.contains("s_endpgm"),
            "Expected real AMDGCN assembly with s_endpgm, got:\n{amd_str}"
        );
    }
}
