use std::fmt;

use crate::arch::{TargetAbi, TargetArch, TargetOs, TargetSpec};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OptLevel {
    O0,
    O1,
    #[default]
    O2,
    O3,
    Os,
    Oz,
    Ofast,
}

impl fmt::Display for OptLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_flag())
    }
}

impl OptLevel {
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "0" | "O0" | "-O0" | "o0" | "-o0" => Some(Self::O0),
            "1" | "O1" | "-O1" | "o1" | "-o1" => Some(Self::O1),
            "2" | "O2" | "-O2" | "o2" | "-o2" => Some(Self::O2),
            "3" | "O3" | "-O3" | "o3" | "-o3" => Some(Self::O3),
            "s" | "Os" | "-Os" | "os" | "-os" => Some(Self::Os),
            "z" | "Oz" | "-Oz" | "oz" | "-oz" => Some(Self::Oz),
            "fast" | "Ofast" | "-Ofast" | "ofast" | "-ofast" => Some(Self::Ofast),
            _ => None,
        }
    }

    pub fn from_u8(level: u8) -> Self {
        match level {
            0 => Self::O0,
            1 => Self::O1,
            2 => Self::O2,
            _ => Self::O3,
        }
    }

    pub fn llvm_numeric(self) -> u8 {
        match self {
            Self::O0 => 0,
            Self::O1 => 1,
            Self::O2 => 2,
            Self::O3 => 3,
            Self::Os => 2,
            Self::Oz => 2,
            Self::Ofast => 3,
        }
    }

    pub fn is_size(self) -> bool {
        matches!(self, Self::Os | Self::Oz)
    }

    pub fn is_minsize(self) -> bool {
        matches!(self, Self::Oz)
    }

    pub fn is_aggressive(self) -> bool {
        matches!(self, Self::O3 | Self::Ofast)
    }

    pub fn is_fast_math(self) -> bool {
        matches!(self, Self::Ofast)
    }

    pub fn as_flag(self) -> &'static str {
        match self {
            Self::O0 => "-O0",
            Self::O1 => "-O1",
            Self::O2 => "-O2",
            Self::O3 => "-O3",
            Self::Os => "-Os",
            Self::Oz => "-Oz",
            Self::Ofast => "-Ofast",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LtoMode {
    None,
    #[default]
    Thin,
    Full,
}

impl fmt::Display for LtoMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl LtoMode {
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "off" | "false" | "no" => Some(Self::None),
            "thin" => Some(Self::Thin),
            "full" | "fat" | "on" | "true" => Some(Self::Full),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Thin => "thin",
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AllocProfile {
    #[default]
    Balanced,
    LowFootprint,
    Throughput,
    Realtime,
}

impl fmt::Display for AllocProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl AllocProfile {
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "balanced" | "default" => Some(Self::Balanced),
            "low-footprint" | "low_footprint" | "low" | "compact" => Some(Self::LowFootprint),
            "throughput" | "high" | "fast" => Some(Self::Throughput),
            "realtime" | "real-time" | "rt" | "low-latency" => Some(Self::Realtime),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::LowFootprint => "low-footprint",
            Self::Throughput => "throughput",
            Self::Realtime => "realtime",
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            Self::Balanced => 0,
            Self::LowFootprint => 1,
            Self::Throughput => 2,
            Self::Realtime => 3,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OptConfig {
    pub level: OptLevel,
    pub target: TargetArch,
    pub target_os: TargetOs,
    pub target_abi: TargetAbi,
    pub cpu: Option<String>,
    pub features: Vec<String>,
    pub lto: LtoMode,
    pub fast_math: bool,
    pub auto_parallel: bool,
    pub parallel_threshold: i64,
    pub runtime_contracts: bool,
    pub emit_opt_report: bool,
    pub alloc_profile: AllocProfile,
}

impl Default for OptConfig {
    fn default() -> Self {
        Self::for_target(OptLevel::O2, TargetSpec::host())
    }
}

impl OptConfig {
    pub fn for_level(level: OptLevel, target: TargetArch) -> Self {
        Self::for_target(level, TargetSpec::from_arch(target))
    }

    pub fn for_target(level: OptLevel, spec: TargetSpec) -> Self {
        let lto = match level {
            OptLevel::O0 | OptLevel::O1 => LtoMode::None,
            OptLevel::O2 | OptLevel::Os | OptLevel::Oz => LtoMode::Thin,
            OptLevel::O3 | OptLevel::Ofast => LtoMode::Full,
        };
        let auto_parallel = level.is_aggressive() && spec.supports_threads();
        let fast_math = level == OptLevel::Ofast;
        Self {
            level,
            target: spec.arch,
            target_os: spec.os,
            target_abi: spec.abi,
            cpu: None,
            features: Vec::new(),
            lto,
            fast_math,
            auto_parallel,
            parallel_threshold: 262_144,
            runtime_contracts: true,
            emit_opt_report: false,
            alloc_profile: AllocProfile::Balanced,
        }
    }

    pub fn target_spec(&self) -> TargetSpec {
        TargetSpec {
            arch: self.target,
            os: self.target_os,
            abi: self.target_abi,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct OptStats {
    pub constants_folded: usize,
    pub consts_propagated: usize,
    pub algebraic_simplifications: usize,
    pub dead_branches_removed: usize,
    pub dead_stmts_removed: usize,
    pub dead_fns_eliminated: usize,
    pub pure_fns_detected: usize,
    pub readonly_fns_detected: usize,
    pub willreturn_fns_detected: usize,
    pub nofree_fns_detected: usize,
    pub nosync_fns_detected: usize,
    pub inline_hints_applied: usize,
    pub noalias_params_verified: usize,
    pub deref_nonnull_params: usize,
    pub tail_calls_detected: usize,
    pub vector_loops_annotated: usize,
    pub verified_while_loops: usize,
    pub parallel_loops_detected: usize,
    pub assumes_emitted: usize,
    pub range_attrs_emitted: usize,
    pub nsw_nuw_ops: usize,
    pub verified_elided_checks: usize,
    pub struct_invariants_assumed: usize,
    pub callee_ensures_assumed: usize,
    pub refinements_assumed: usize,
    pub intrinsics_lowered: usize,
    pub ir_lines_before: usize,
    pub ir_lines_after: usize,
    pub ast_opt_ms: u64,
    pub llvm_opt_ms: u64,
    pub cgu_total: usize,
    pub cgu_cached: usize,
    pub cgu_compiled: usize,
}

impl OptStats {
    pub fn format_report(&self, cfg: &OptConfig) -> String {
        let cpu = cfg.target.resolved_cpu(cfg.cpu.as_deref(), cfg.level);
        let feats = cfg
            .target
            .resolved_features(cfg.cpu.as_deref(), &cfg.features, cfg.level);
        let feats_str = if feats.is_empty() {
            "(cpu default)".to_string()
        } else {
            feats.join(",")
        };
        let ir_delta = if self.ir_lines_before > 0 {
            let pct = ((self.ir_lines_after as f64 - self.ir_lines_before as f64)
                / self.ir_lines_before as f64)
                * 100.0;
            format!(
                "{} -> {} ({:+.1}%)",
                self.ir_lines_before, self.ir_lines_after, pct
            )
        } else {
            format!("{} -> {}", self.ir_lines_before, self.ir_lines_after)
        };

        let mut out = String::new();
        out.push_str("=== Demantoid Optimization Report ===\n");
        out.push_str(&format!(
            "  {:<28} {} ({})\n",
            "Target:",
            cfg.target,
            cfg.target_spec().triple()
        ));
        out.push_str(&format!(
            "  {:<28} {} (LLVM -O{}, LTO: {})\n",
            "Opt Level:",
            cfg.level.as_flag(),
            cfg.level.llvm_numeric(),
            cfg.lto.as_str()
        ));
        out.push_str(&format!("  {:<28} {}\n", "CPU:", cpu));
        out.push_str(&format!("  {:<28} {}\n", "Features:", feats_str));
        out.push_str(&format!(
            "  {:<28} fast-math={}, auto-parallel={} (threshold={}), contracts={}\n",
            "Flags:",
            cfg.fast_math,
            cfg.auto_parallel,
            cfg.parallel_threshold,
            cfg.runtime_contracts
        ));
        out.push_str("--- AST & Interprocedural Passes ---\n");
        out.push_str(&format!("  {:<28} {}\n", "Constants folded:", self.constants_folded));
        out.push_str(&format!("  {:<28} {}\n", "Constants propagated:", self.consts_propagated));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "Algebraic simplifications:", self.algebraic_simplifications
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "Dead branches removed:", self.dead_branches_removed
        ));
        out.push_str(&format!("  {:<28} {}\n", "Dead stmts removed:", self.dead_stmts_removed));
        out.push_str(&format!("  {:<28} {}\n", "Dead fns eliminated:", self.dead_fns_eliminated));
        out.push_str("--- Semantic & Loop Analyses ---\n");
        out.push_str(&format!("  {:<28} {}\n", "Pure fns (memory(none)):", self.pure_fns_detected));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "ReadOnly fns (memory(read)):", self.readonly_fns_detected
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "WillReturn fns:", self.willreturn_fns_detected
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "NoFree fns (no_alloc/pure):", self.nofree_fns_detected
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "NoSync fns:", self.nosync_fns_detected
        ));
        out.push_str(&format!("  {:<28} {}\n", "Inline hints applied:", self.inline_hints_applied));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "NoAlias params verified:", self.noalias_params_verified
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "NonNull/Deref params:", self.deref_nonnull_params
        ));
        out.push_str(&format!("  {:<28} {}\n", "Tail-recursive fns:", self.tail_calls_detected));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "Vectorizable loops:", self.vector_loops_annotated
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "Verified bounded while loops:", self.verified_while_loops
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "Parallel reduction loops:", self.parallel_loops_detected
        ));
        out.push_str("--- Verification-Driven Optimizations ---\n");
        out.push_str(&format!("  {:<28} {}\n", "Assumes emitted:", self.assumes_emitted));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "  Refinements assumed:", self.refinements_assumed
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "  Struct invariants assumed:", self.struct_invariants_assumed
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "  Callee ensures assumed:", self.callee_ensures_assumed
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "Range attrs emitted:", self.range_attrs_emitted
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "Proven nsw/nuw ops:", self.nsw_nuw_ops
        ));
        out.push_str(&format!(
            "  {:<28} {}\n",
            "Verified elided checks:", self.verified_elided_checks
        ));
        out.push_str("--- Backend & IR ---\n");
        out.push_str(&format!("  {:<28} {}\n", "Intrinsics lowered:", self.intrinsics_lowered));
        out.push_str(&format!("  {:<28} {}\n", "LLVM IR lines:", ir_delta));
        if self.cgu_total > 0 {
            out.push_str(&format!(
                "  {:<28} {} total ({} cached, {} compiled)\n",
                "Incremental CGUs:", self.cgu_total, self.cgu_cached, self.cgu_compiled
            ));
        }
        out.push_str(&format!(
            "  {:<28} ast={}ms, llvm={}ms (total={}ms)\n",
            "Timing:",
            self.ast_opt_ms,
            self.llvm_opt_ms,
            self.ast_opt_ms + self.llvm_opt_ms
        ));
        out
    }
}
