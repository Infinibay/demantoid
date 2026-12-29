pub mod testing;
pub use testing::{factory_seq_hash, mock_target_hash};

pub use demantoid_ast::{CfgContext, CfgPredicate, TargetOs};

mod checker;
mod collect;
mod disambig;
mod exprs;
mod generics;
mod items;
mod loader;
mod patterns;
mod stmts;
mod types;

#[cfg(test)]
mod tests;

pub use loader::{
    check_str, check_str_with_cfg, check_with_imports, check_with_imports_and_aliases,
    check_with_imports_and_cfg, load_and_check, load_and_check_with_cfg, resolve_import_path,
};
pub use types::{CheckedProgram, FnSig, StructInfo, TraitInfo, Ty};

pub(crate) use checker::{Checker, MAX_TYPECK_DEPTH};
pub(crate) use types::{FnCtx, Origin, VarInfo};
