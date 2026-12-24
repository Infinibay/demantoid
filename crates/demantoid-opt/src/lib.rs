pub mod analysis;
pub mod arch;
pub mod config;
pub mod passes;

pub use analysis::{
    is_safe_assume_expr, rewrite_self_to_ident, split_conjunctions, AssumeBaseTy,
    CalleeEnsuresFact, FnOptInfo, InlineHint, IntRangeBound, ParallelLoopInfo, ProgramAnalysis,
    Purity, ReductionOp,
};
pub use arch::{TargetAbi, TargetArch, TargetOs, TargetSpec};
pub use config::{LtoMode, OptConfig, OptLevel, OptStats};
pub use passes::optimize_program;

#[cfg(test)]
mod tests;
