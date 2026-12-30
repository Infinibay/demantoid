pub(crate) mod coerce;
pub(crate) mod layout;

use std::collections::HashMap;

use demantoid_ast::*;
use demantoid_opt::{TargetArch, TargetSpec};

use crate::testing::MockHandleCgInfo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CgTy {
    Void,
    I1,
    I8,
    I16,
    I32,
    I64,
    I128,
    U8,
    U16,
    U32,
    U64,
    U128,
    Char,
    F16,
    BF16,
    F8E4M3,
    F8E5M2,
    F4E2M1,
    F4x2,
    GpuSlice(Box<CgTy>),
    F32,
    F64,
    SimdVec(Box<CgTy>, usize),
    BitOnesIter,
    RawPtr,
    DmString,
    DmStr,
    DmBytes,
    DmRegion,
    DmArray(Box<CgTy>),
    DmPool(Box<CgTy>),
    PoolCursor(Box<CgTy>),
    DmShared(Box<CgTy>),
    Box(Box<CgTy>),
    DmHandle(Box<CgTy>),
    FixedArray(Box<CgTy>, usize),
    Struct(String),
    Enum(String),
    PayloadEnum(String),
    Option(Box<CgTy>),
    Result(Box<CgTy>, Box<CgTy>),
    Tuple(Vec<CgTy>),
    Fn {
        params: Vec<CgTy>,
        ret: Box<CgTy>,
    },
    TaskScope,
    TaskHandle(Box<CgTy>),
    MockHandle(Box<MockHandleCgInfo>),
    Expectation(Box<CgTy>),
}

impl CgTy {
    pub(crate) fn is_aggregate(&self) -> bool {
        match self {
            CgTy::Expectation(inner) => inner.is_aggregate(),
            CgTy::DmString
            | CgTy::DmStr
            | CgTy::DmBytes
            | CgTy::GpuSlice(_)
            | CgTy::DmArray(_)
            | CgTy::DmPool(_)
            | CgTy::PoolCursor(_)
            | CgTy::DmHandle(_)
            | CgTy::FixedArray(_, _)
            | CgTy::Struct(_)
            | CgTy::PayloadEnum(_)
            | CgTy::Result(_, _)
            | CgTy::Tuple(_)
            | CgTy::TaskHandle(_) => true,
            CgTy::Option(inner) => !matches!(inner.as_ref(), CgTy::I1 | CgTy::Enum(_) | CgTy::Box(_)),
            _ => false,
        }
    }

    pub(crate) fn is_niche_option_bool(&self) -> bool {
        matches!(self, CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::I1))
    }

    pub(crate) fn is_niche_option_enum(&self) -> bool {
        matches!(self, CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Enum(_)))
    }

    pub(crate) fn is_niche_option_box(&self) -> bool {
        matches!(self, CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Box(_)))
    }

    pub(crate) fn is_niche_option_handle(&self) -> bool {
        matches!(self, CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::DmHandle(_)))
    }

    pub(crate) fn is_niche_option_cursor(&self) -> bool {
        matches!(self, CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::PoolCursor(_)))
    }

    pub(crate) fn is_niche_option(&self) -> bool {
        self.is_niche_option_bool()
            || self.is_niche_option_enum()
            || self.is_niche_option_box()
            || self.is_niche_option_handle()
            || self.is_niche_option_cursor()
    }

    pub(crate) fn result_union_layout(
        ok: &CgTy,
        err: &CgTy,
        spec: TargetSpec,
        structs: &HashMap<String, StructLayout>,
        payload_enums: &HashMap<String, EnumLayout>,
    ) -> (usize, usize, &'static str, usize, usize, usize) {
        let ok_s = ok.slot_size(spec, structs, payload_enums);
        let ok_a = ok.align_of(spec, structs, payload_enums).max(1);
        let err_s = err.slot_size(spec, structs, payload_enums);
        let err_a = err.align_of(spec, structs, payload_enums).max(1);
        let payload_bytes = ok_s.max(err_s).max(1);
        let max_a = ok_a.max(err_a).max(1);
        let (unit_ty, unit_bytes, unit_align) = if max_a >= 16 {
            ("i128", 16usize, 16usize)
        } else if max_a >= 8 && spec.i64_align() >= 8 {
            ("i64", 8usize, 8usize)
        } else if max_a >= 4 {
            ("i32", 4usize, 4usize)
        } else if max_a >= 2 {
            ("i16", 2usize, 2usize)
        } else {
            ("i8", 1usize, 1usize)
        };
        let unit_count = payload_bytes.div_ceil(unit_bytes).max(1);
        let payload_off = (1 + unit_align - 1) & !(unit_align - 1);
        let final_align = max_a.max(unit_align);
        let total_size = ((payload_off + unit_count * unit_bytes) + final_align - 1) & !(final_align - 1);
        (payload_bytes, final_align, unit_ty, unit_count, unit_align, total_size)
    }

    pub(crate) fn is_unsigned(&self) -> bool {
        matches!(
            self,
            CgTy::U8 | CgTy::U16 | CgTy::U32 | CgTy::U64 | CgTy::U128 | CgTy::Char
        )
    }

    pub(crate) fn is_float(&self) -> bool {
        matches!(
            self,
            CgTy::F16
                | CgTy::BF16
                | CgTy::F8E4M3
                | CgTy::F8E5M2
                | CgTy::F4E2M1
                | CgTy::F32
                | CgTy::F64
        )
    }

    pub(crate) fn is_sub16_float(&self) -> bool {
        matches!(self, CgTy::F8E4M3 | CgTy::F8E5M2 | CgTy::F4E2M1)
    }

    pub(crate) fn float_bits(&self) -> u32 {
        match self {
            CgTy::F4E2M1 => 4,
            CgTy::F8E4M3 | CgTy::F8E5M2 => 8,
            CgTy::F16 | CgTy::BF16 => 16,
            CgTy::F32 => 32,
            CgTy::F64 => 64,
            _ => 64,
        }
    }

    pub(crate) fn is_int(&self) -> bool {
        matches!(
            self,
            CgTy::I1
                | CgTy::I8
                | CgTy::I16
                | CgTy::I32
                | CgTy::I64
                | CgTy::I128
                | CgTy::U8
                | CgTy::U16
                | CgTy::U32
                | CgTy::U64
                | CgTy::U128
                | CgTy::Char
                | CgTy::Enum(_)
        )
    }

    pub(crate) fn int_bits(&self) -> u32 {
        match self {
            CgTy::I1 => 1,
            CgTy::I8 | CgTy::U8 => 8,
            CgTy::I16 | CgTy::U16 => 16,
            CgTy::I32 | CgTy::U32 | CgTy::Char | CgTy::Enum(_) => 32,
            CgTy::I64 | CgTy::U64 => 64,
            CgTy::I128 | CgTy::U128 => 128,
            _ => 64,
        }
    }

    pub(crate) fn llvm_slot_name(&self, arch: TargetArch) -> String {
        if matches!(self, CgTy::Void) {
            "i8".to_string()
        } else {
            self.llvm_name(arch)
        }
    }

    pub(crate) fn llvm_name(&self, arch: TargetArch) -> String {
        match self {
            CgTy::Void => "void".to_string(),
            CgTy::I1 => "i1".to_string(),
            CgTy::I8 | CgTy::U8 | CgTy::F8E4M3 | CgTy::F8E5M2 | CgTy::F4E2M1 | CgTy::F4x2 => {
                "i8".to_string()
            }
            CgTy::I16 | CgTy::U16 => "i16".to_string(),
            CgTy::I32 | CgTy::U32 | CgTy::Char | CgTy::Enum(_) => "i32".to_string(),
            CgTy::I64 | CgTy::U64 | CgTy::BitOnesIter => "i64".to_string(),
            CgTy::I128 | CgTy::U128 => "i128".to_string(),
            CgTy::F16 => "half".to_string(),
            CgTy::BF16 => "bfloat".to_string(),
            CgTy::F32 => "float".to_string(),
            CgTy::F64 => "double".to_string(),
            CgTy::SimdVec(elem, n) => format!("<{n} x {}>", elem.llvm_name(arch)),
            CgTy::RawPtr | CgTy::TaskScope | CgTy::Fn { .. } => "ptr".to_string(),
            CgTy::DmString => "%DmString".to_string(),
            CgTy::DmStr | CgTy::DmBytes | CgTy::GpuSlice(_) => "%DmStr".to_string(),
            CgTy::DmRegion | CgTy::DmShared(_) | CgTy::Box(_) => "ptr".to_string(),
            CgTy::DmArray(_) => "%DmArray".to_string(),
            CgTy::DmPool(_) => "%DmPool".to_string(),
            CgTy::PoolCursor(_) => "%DmPoolCursor".to_string(),
            CgTy::DmHandle(_) => "%DmHandle".to_string(),
            CgTy::FixedArray(elem, n) => format!("[{n} x {}]", elem.llvm_slot_name(arch)),
            CgTy::Struct(name) => format!("%struct.{name}"),
            CgTy::PayloadEnum(name) => format!("%enum.{name}"),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::I1) => "i8".to_string(),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Enum(_)) => "i32".to_string(),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Box(_)) => "ptr".to_string(),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::DmHandle(_)) => "%DmHandle".to_string(),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::PoolCursor(_)) => "%DmPoolCursor".to_string(),
            CgTy::Option(inner) => format!("{{ i8, {} }}", inner.llvm_slot_name(arch)),
            CgTy::Result(ok, err) => format!("%res.{}__{}", ok.mangle(), err.mangle()),
            CgTy::Tuple(elems) => {
                if elems.is_empty() {
                    "{ i8 }".to_string()
                } else {
                    let parts: Vec<_> = elems.iter().map(|e| e.llvm_slot_name(arch)).collect();
                    format!("{{ {} }}", parts.join(", "))
                }
            }
            CgTy::TaskHandle(_) => "{ ptr, ptr }".to_string(),
            CgTy::MockHandle(_) => "i64".to_string(),
            CgTy::Expectation(inner) => inner.llvm_name(arch),
        }
    }

    pub(crate) fn align_of(
        &self,
        spec: TargetSpec,
        structs: &HashMap<String, StructLayout>,
        payload_enums: &HashMap<String, EnumLayout>,
    ) -> usize {
        let p = spec.arch.ptr_bytes();
        match self {
            CgTy::Void => 1,
            CgTy::I1 | CgTy::I8 | CgTy::U8 | CgTy::F8E4M3 | CgTy::F8E5M2 | CgTy::F4E2M1 | CgTy::F4x2 => 1,
            CgTy::I16 | CgTy::U16 | CgTy::F16 | CgTy::BF16 => 2,
            CgTy::I32 | CgTy::U32 | CgTy::Char | CgTy::F32 | CgTy::Enum(_) => 4,
            CgTy::I64 | CgTy::U64 | CgTy::F64 | CgTy::BitOnesIter | CgTy::MockHandle(_) => {
                spec.i64_align()
            }
            CgTy::I128 | CgTy::U128 => 16,
            CgTy::SimdVec(elem, n) => {
                let total = elem.byte_size(spec, structs, payload_enums) * n;
                total.next_power_of_two().clamp(1, 64)
            }
            CgTy::RawPtr
            | CgTy::Fn { .. }
            | CgTy::DmRegion
            | CgTy::DmShared(_)
            | CgTy::Box(_)
            | CgTy::DmString
            | CgTy::DmStr
            | CgTy::DmBytes
            | CgTy::GpuSlice(_)
            | CgTy::DmArray(_)
            | CgTy::DmPool(_)
            | CgTy::PoolCursor(_)
            | CgTy::TaskScope
            | CgTy::TaskHandle(_) => p,
            CgTy::DmHandle(_) => 4,
            CgTy::FixedArray(elem, _) => elem.align_of(spec, structs, payload_enums),
            CgTy::Struct(name) => structs.get(name).map(|s| s.align).unwrap_or(1),
            CgTy::PayloadEnum(name) => payload_enums.get(name).map(|e| e.total_align).unwrap_or(4),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::I1) => 1,
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Enum(_)) => 4,
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Box(_)) => p,
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::DmHandle(_)) => 4,
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::PoolCursor(_)) => p,
            CgTy::Option(inner) => inner.align_of(spec, structs, payload_enums).max(1),
            CgTy::Result(ok, err) => {
                Self::result_union_layout(ok, err, spec, structs, payload_enums).1
            }
            CgTy::Tuple(elems) => elems
                .iter()
                .map(|e| e.align_of(spec, structs, payload_enums))
                .max()
                .unwrap_or(1),
            CgTy::Expectation(inner) => inner.align_of(spec, structs, payload_enums),
        }
    }

    pub(crate) fn llvm_align_of(
        &self,
        spec: TargetSpec,
        structs: &HashMap<String, StructLayout>,
        payload_enums: &HashMap<String, EnumLayout>,
    ) -> usize {
        match self {
            CgTy::FixedArray(elem, _) => elem.llvm_align_of(spec, structs, payload_enums),
            CgTy::Struct(name) => structs.get(name).map(|s| s.llvm_align).unwrap_or(1),
            CgTy::PayloadEnum(name) => payload_enums.get(name).map(|e| e.llvm_align).unwrap_or(1),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::I1) => 1,
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Enum(_)) => 4,
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Box(_)) => spec.arch.ptr_bytes(),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::DmHandle(_)) => 4,
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::PoolCursor(_)) => spec.arch.ptr_bytes(),
            CgTy::Option(inner) => inner.llvm_align_of(spec, structs, payload_enums).max(1),
            CgTy::Result(ok, err) => {
                Self::result_union_layout(ok, err, spec, structs, payload_enums).4
            }
            CgTy::Tuple(elems) => elems
                .iter()
                .map(|e| e.llvm_align_of(spec, structs, payload_enums))
                .max()
                .unwrap_or(1),
            _ => self.align_of(spec, structs, payload_enums),
        }
    }

    pub(crate) fn slot_size(
        &self,
        spec: TargetSpec,
        structs: &HashMap<String, StructLayout>,
        payload_enums: &HashMap<String, EnumLayout>,
    ) -> usize {
        if matches!(self, CgTy::Void) {
            1
        } else {
            self.byte_size(spec, structs, payload_enums)
        }
    }

    pub(crate) fn byte_size(
        &self,
        spec: TargetSpec,
        structs: &HashMap<String, StructLayout>,
        payload_enums: &HashMap<String, EnumLayout>,
    ) -> usize {
        let p = spec.arch.ptr_bytes();
        match self {
            CgTy::Void => 0,
            CgTy::I1 | CgTy::I8 | CgTy::U8 | CgTy::F8E4M3 | CgTy::F8E5M2 | CgTy::F4E2M1 | CgTy::F4x2 => 1,
            CgTy::I16 | CgTy::U16 | CgTy::F16 | CgTy::BF16 => 2,
            CgTy::I32 | CgTy::U32 | CgTy::Char | CgTy::F32 | CgTy::Enum(_) => 4,
            CgTy::I64 | CgTy::U64 | CgTy::F64 | CgTy::BitOnesIter | CgTy::MockHandle(_) => 8,
            CgTy::I128 | CgTy::U128 => 16,
            CgTy::SimdVec(elem, n) => {
                if matches!(elem.as_ref(), CgTy::I1) {
                    (*n).div_ceil(8).max(1)
                } else {
                    elem.byte_size(spec, structs, payload_enums) * n
                }
            }
            CgTy::RawPtr | CgTy::Fn { .. } | CgTy::DmRegion | CgTy::DmShared(_) | CgTy::Box(_) | CgTy::TaskScope => p,
            CgTy::TaskHandle(_) => p * 2,
            CgTy::DmString => p * 3,
            CgTy::DmStr | CgTy::DmBytes | CgTy::GpuSlice(_) => p * 2,
            CgTy::DmArray(_) => p * 4,
            CgTy::DmPool(_) => p * 5,
            CgTy::PoolCursor(_) => p + 8,
            CgTy::DmHandle(_) => 8,
            CgTy::FixedArray(elem, n) => elem.slot_size(spec, structs, payload_enums) * n,
            CgTy::Struct(name) => structs.get(name).map(|s| s.size).unwrap_or(8),
            CgTy::PayloadEnum(name) => payload_enums.get(name).map(|e| e.total_size).unwrap_or(8),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::I1) => 1,
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Enum(_)) => 4,
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Box(_)) => p,
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::DmHandle(_)) => 8,
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::PoolCursor(_)) => p + 8,
            CgTy::Option(inner) => {
                let s = inner.slot_size(spec, structs, payload_enums);
                let a = inner.align_of(spec, structs, payload_enums).max(1);
                let off = (1 + a - 1) & !(a - 1);
                ((off + s) + a - 1) & !(a - 1)
            }
            CgTy::Result(ok, err) => {
                Self::result_union_layout(ok, err, spec, structs, payload_enums).5
            }
            CgTy::Tuple(elems) => {
                let mut offset = 0usize;
                let mut max_align = 1usize;
                for e in elems {
                    let a = e.align_of(spec, structs, payload_enums).max(1);
                    let s = e.slot_size(spec, structs, payload_enums);
                    offset = (offset + a - 1) & !(a - 1);
                    offset += s;
                    max_align = max_align.max(a);
                }
                if offset == 0 {
                    1
                } else {
                    (offset + max_align - 1) & !(max_align - 1)
                }
            }
            CgTy::Expectation(inner) => inner.byte_size(spec, structs, payload_enums),
        }
    }

    pub(crate) fn mangle(&self) -> String {
        match self {
            CgTy::Void => "void".to_string(),
            CgTy::I1 => "i1".to_string(),
            CgTy::I8 => "i8".to_string(),
            CgTy::I16 => "i16".to_string(),
            CgTy::I32 => "i32".to_string(),
            CgTy::I64 => "i64".to_string(),
            CgTy::I128 => "i128".to_string(),
            CgTy::U8 => "u8".to_string(),
            CgTy::U16 => "u16".to_string(),
            CgTy::U32 => "u32".to_string(),
            CgTy::U64 => "u64".to_string(),
            CgTy::U128 => "u128".to_string(),
            CgTy::Char => "char".to_string(),
            CgTy::F16 => "f16".to_string(),
            CgTy::BF16 => "bf16".to_string(),
            CgTy::F8E4M3 => "f8e4m3".to_string(),
            CgTy::F8E5M2 => "f8e5m2".to_string(),
            CgTy::F4E2M1 => "f4e2m1".to_string(),
            CgTy::F4x2 => "f4x2".to_string(),
            CgTy::GpuSlice(t) => format!("GpuSlice_{}", t.mangle()),
            CgTy::F32 => "f32".to_string(),
            CgTy::F64 => "f64".to_string(),
            CgTy::SimdVec(e, n) => format!("vec{n}_{}", e.mangle()),
            CgTy::BitOnesIter => "bitones".to_string(),
            CgTy::RawPtr => "ptr".to_string(),
            CgTy::DmString => "DmString".to_string(),
            CgTy::DmStr => "DmStr".to_string(),
            CgTy::DmBytes => "DmBytes".to_string(),
            CgTy::DmRegion => "DmRegion".to_string(),
            CgTy::DmArray(t) => format!("Arr_{}", t.mangle()),
            CgTy::DmPool(t) => format!("Pool_{}", t.mangle()),
            CgTy::PoolCursor(t) => format!("PoolCursor_{}", t.mangle()),
            CgTy::DmShared(t) => format!("Shared_{}", t.mangle()),
            CgTy::Box(t) => format!("Box_{}", t.mangle()),
            CgTy::DmHandle(t) => format!("Handle_{}", t.mangle()),
            CgTy::FixedArray(t, n) => format!("FA{n}_{}", t.mangle()),
            CgTy::Struct(s) => s.clone(),
            CgTy::Enum(e) | CgTy::PayloadEnum(e) => e.clone(),
            CgTy::Option(t) => format!("Opt_{}", t.mangle()),
            CgTy::Result(ok, err) => format!("Res_{}_{}", ok.mangle(), err.mangle()),
            CgTy::Tuple(ts) => {
                let parts: Vec<_> = ts.iter().map(|t| t.mangle()).collect();
                format!("Tup_{}", parts.join("_"))
            }
            CgTy::Fn { params, ret } => {
                let parts: Vec<_> = params.iter().map(|t| t.mangle()).collect();
                format!("Fn_{}_R_{}", parts.join("_"), ret.mangle())
            }
            CgTy::TaskScope => "TaskScope".to_string(),
            CgTy::TaskHandle(t) => format!("Task_{}", t.mangle()),
            CgTy::MockHandle(_) => "MockHandle".to_string(),
            CgTy::Expectation(t) => format!("Exp_{}", t.mangle()),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct StructLayout {
    pub(crate) fields: Vec<(String, CgTy)>,
    pub(crate) field_offsets: Vec<usize>,
    pub(crate) llvm_fields: Vec<String>,
    pub(crate) llvm_field_indices: Vec<usize>,
    pub(crate) llvm_align: usize,
    pub(crate) size: usize,
    pub(crate) align: usize,
    pub(crate) repr_c: bool,
    pub(crate) packed: bool,
    pub(crate) explicit_align: Option<usize>,
}

impl StructLayout {
    pub(crate) fn llvm_field_idx(&self, logical_idx: usize) -> usize {
        self.llvm_field_indices
            .get(logical_idx)
            .copied()
            .unwrap_or(logical_idx)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EnumVariantLayout {
    pub(crate) tag: i32,
    pub(crate) field_tys: Vec<CgTy>,
    pub(crate) payload_offset: usize,
    pub(crate) field_offsets: Vec<usize>,
    pub(crate) end_offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EnumLayout {
    pub(crate) variants: HashMap<String, EnumVariantLayout>,
    pub(crate) tag_bytes: usize,
    pub(crate) unit_ty: &'static str,
    pub(crate) unit_bytes: usize,
    pub(crate) unit_count: usize,
    pub(crate) llvm_align: usize,
    pub(crate) total_size: usize,
    pub(crate) total_align: usize,
}

impl EnumLayout {
    pub(crate) fn tag_llvm_ty(&self) -> &'static str {
        match self.tag_bytes {
            1 => "i8",
            2 => "i16",
            _ => "i32",
        }
    }

    pub(crate) fn tag_bits(&self) -> u32 {
        (self.tag_bytes * 8) as u32
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ExternFnMeta {
    pub(crate) lib_name: String,
    pub(crate) method_name: String,
    pub(crate) c_name: String,
    pub(crate) params: Vec<(ParamMode, String, CgTy)>,
    pub(crate) ret: CgTy,
    pub(crate) calling_conv: CallingConv,
}

#[derive(Debug, Clone)]
pub(crate) struct FnMeta {
    pub(crate) llvm_name: String,
    pub(crate) analysis_key: String,
    pub(crate) params: Vec<(ParamMode, String, CgTy)>,
    pub(crate) param_defaults: Vec<Option<Expr>>,
    pub(crate) ret: CgTy,
    pub(crate) is_method_of: Option<String>,
    pub(crate) is_async: bool,
    pub(crate) calling_conv: CallingConv,
    pub(crate) is_c_abi: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Val {
    /// For scalars: SSA value (e.g. `%t3`, `42`). For aggregates: `ptr` to stack storage!
    pub(crate) reg: String,
    pub(crate) ty: CgTy,
}

#[derive(Debug, Clone)]
pub(crate) struct LocalSlot {
    pub(crate) ptr: String,
    pub(crate) ty: CgTy,
}

