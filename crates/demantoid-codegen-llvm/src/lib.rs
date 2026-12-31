//! LLVM 23 IR code generator and native/cross-target compiler for Demantoid.

pub mod gpu_codegen;
pub mod incremental;
pub mod pipeline;

mod calls;
mod dm_meta_emit;
mod emit;
mod expr;
mod items;
mod runtime;
mod stmt;
mod testing;
mod types;

#[cfg(test)]
mod tests;

pub use demantoid_opt::{
    AllocProfile, LtoMode, OptConfig, OptLevel, OptStats, TargetAbi, TargetArch, TargetOs,
    TargetSpec,
};
pub use emit::{
    compile_to_native, compile_to_native_full, emit_llvm_ir, emit_llvm_ir_with_stats,
    CodegenOptions, ContractMode,
};
pub use pipeline::{resolve_rust_runtime_lib, EmitTargets, LinkConfig};

pub(crate) use emit::ctx::{
    parse_int_literal, parse_int_literal_i128, parse_int_literal_u128, sanitize_sym,
    CoalescedArrayBounds, DropVar, FnEmitCtx, InlineRetFrame, UncheckedArrayInfo,
    UncheckedPushInfo, YieldTarget,
};
pub(crate) use emit::LlvmCodegen;
pub(crate) use types::{
    CgTy, EnumLayout, EnumVariantLayout, ExternFnMeta, FnMeta, LocalSlot, StructLayout, Val,
};
