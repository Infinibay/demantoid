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
mod tests {
    use super::*;
    use demantoid_ast::*;
    use demantoid_typeck::check_str;

    fn find_fn<'a>(prog: &'a Program, name: &str) -> Option<&'a FnDecl> {
        for item in &prog.items {
            match &item.kind {
                ItemKind::Fn(f) if f.name == name => return Some(f),
                ItemKind::Module(m) => {
                    for sub in &m.items {
                        if let ItemKind::Fn(f) = &sub.kind {
                            if f.name == name {
                                return Some(f);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn fn_body_stmts(f: &FnDecl) -> &[Stmt] {
        match f.body.as_ref().expect("fn body") {
            FnBody::Block(s) => s,
            FnBody::Expr(_) => panic!("expected block body"),
        }
    }

    fn assert_no_negative_int_lit_in_expr(expr: &Expr) {
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                assert!(
                    !raw.starts_with('-'),
                    "CRITICAL: found negative IntLit({raw:?}); must use UnaryOp::Neg!"
                );
            }
            ExprKind::Unary { expr, .. } => assert_no_negative_int_lit_in_expr(expr),
            ExprKind::Binary { left, right, .. } => {
                assert_no_negative_int_lit_in_expr(left);
                assert_no_negative_int_lit_in_expr(right);
            }
            ExprKind::Call { callee, args, .. } => {
                assert_no_negative_int_lit_in_expr(callee);
                for a in args {
                    assert_no_negative_int_lit_in_expr(&a.value);
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                if let IfCond::Expr(c) = cond.as_ref() {
                    assert_no_negative_int_lit_in_expr(c);
                }
                for s in then_branch {
                    assert_no_negative_int_lit_in_stmt(s);
                }
                for (_, b) in elsifs {
                    for s in b {
                        assert_no_negative_int_lit_in_stmt(s);
                    }
                }
                if let Some(eb) = else_branch {
                    for s in eb {
                        assert_no_negative_int_lit_in_stmt(s);
                    }
                }
            }
            _ => {}
        }
    }

    fn assert_no_negative_int_lit_in_stmt(stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
                assert_no_negative_int_lit_in_expr(e)
            }
            StmtKind::Assign { value, .. } => assert_no_negative_int_lit_in_expr(value),
            StmtKind::Return { value: Some(e), .. } => assert_no_negative_int_lit_in_expr(e),
            StmtKind::While { cond, body, .. } => {
                assert_no_negative_int_lit_in_expr(cond);
                for s in body {
                    assert_no_negative_int_lit_in_stmt(s);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn target_arch_profiles_and_features() {
        assert_eq!(TargetArch::from_str("x86_64"), Some(TargetArch::X86_64));
        assert_eq!(TargetArch::from_str("amd64"), Some(TargetArch::X86_64));
        assert_eq!(TargetArch::from_str("i686"), Some(TargetArch::X86));
        assert_eq!(TargetArch::from_str("aarch64"), Some(TargetArch::Arm64));
        assert_eq!(TargetArch::from_str("armv7"), Some(TargetArch::Arm32));
        assert_eq!(TargetArch::from_str("rv64"), Some(TargetArch::Riscv64));
        assert_eq!(TargetArch::from_str("wasm"), Some(TargetArch::Wasm32));
        assert_eq!(TargetArch::from_str("unknown"), None);

        assert!(TargetArch::X86_64.is_64bit());
        assert!(TargetArch::Arm64.is_64bit());
        assert!(TargetArch::Riscv64.is_64bit());
        assert!(!TargetArch::X86.is_64bit());
        assert!(!TargetArch::Arm32.is_64bit());
        assert!(!TargetArch::Wasm32.is_64bit());

        assert_eq!(TargetArch::X86_64.size_ty(), "i64");
        assert_eq!(TargetArch::X86_64.ptr_bytes(), 8);
        assert_eq!(TargetArch::X86_64.string_bytes(), 24);
        assert_eq!(TargetArch::Wasm32.size_ty(), "i32");
        assert_eq!(TargetArch::Wasm32.ptr_bytes(), 4);
        assert_eq!(TargetArch::Wasm32.string_bytes(), 12);
        assert!(!TargetArch::Wasm32.supports_pthreads());
        assert!(TargetArch::Arm64.supports_pthreads());

        // Exact LLVM 23.1.7 datalayouts and triples
        assert_eq!(TargetArch::X86_64.triple(), "x86_64-pc-linux-gnu");
        assert_eq!(
            TargetArch::X86_64.datalayout(),
            "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
        );
        assert_eq!(
            TargetArch::Riscv64.datalayout(),
            "e-m:e-p:64:64-i64:64-i128:128-n32:64-S128"
        );
        assert_eq!(
            TargetArch::Wasm32.datalayout(),
            "e-m:e-p:32:32-p10:8:8-p20:8:8-i64:64-i128:128-n32:64-S128-ni:1:10:20"
        );

        // Native CPU on X86_64 O3 must not inject conflicting default features
        assert_eq!(TargetArch::X86_64.default_cpu(OptLevel::O3), "native");
        assert!(TargetArch::X86_64
            .resolved_features(None, &[], OptLevel::O3)
            .is_empty());
        assert_eq!(
            TargetArch::X86_64.resolved_features(
                Some("native"),
                &["+fma".to_string()],
                OptLevel::O2
            ),
            vec!["+fma".to_string()]
        );
        assert_eq!(
            TargetArch::X86_64.resolved_features(None, &[], OptLevel::O2),
            vec!["+sse4.2".to_string(), "+popcnt".to_string()]
        );
        assert_eq!(
            TargetArch::Arm64.default_cpu(OptLevel::O3),
            "neoverse-v2"
        );
        assert!(!TargetArch::Arm64
            .default_features(OptLevel::O3)
            .contains(&"+sve"));
        assert!(!TargetArch::Riscv64
            .default_features(OptLevel::O3)
            .contains(&"+v"));
        assert!(TargetArch::Arm64
            .resolved_features(Some("apple-m2"), &[], OptLevel::O3)
            .is_empty());
        assert_eq!(TargetArch::X86_64.vector_width_hint(OptLevel::O3), 4);
        assert_eq!(TargetArch::X86_64.interleave_count_hint(OptLevel::O3), 4);
        assert_eq!(TargetArch::X86_64.interleave_count_hint(OptLevel::O2), 2);

        // Multi-OS TargetSpec triples & datalayouts
        let win_gnu = TargetSpec::parse("x86_64-pc-windows-gnu").unwrap();
        assert_eq!(win_gnu.arch, TargetArch::X86_64);
        assert_eq!(win_gnu.os, TargetOs::Windows);
        assert_eq!(win_gnu.triple(), "x86_64-pc-windows-gnu");
        assert!(win_gnu.datalayout().starts_with("e-m:w-"));

        let win_msvc = TargetSpec::parse("x86_64-pc-windows-msvc").unwrap();
        assert_eq!(win_msvc.triple(), "x86_64-pc-windows-msvc");
        assert_eq!(TargetSpec::parse("windows").unwrap().os, TargetOs::Windows);

        let win_arm64 = TargetSpec::parse("aarch64-pc-windows-msvc").unwrap();
        assert_eq!(win_arm64.arch, TargetArch::Arm64);
        assert_eq!(win_arm64.os, TargetOs::Windows);
        assert_eq!(win_arm64.triple(), "aarch64-pc-windows-msvc");

        let mac_arm64 = TargetSpec::parse("aarch64-apple-darwin").unwrap();
        assert_eq!(mac_arm64.arch, TargetArch::Arm64);
        assert_eq!(mac_arm64.os, TargetOs::Macos);
        assert_eq!(mac_arm64.triple(), "aarch64-apple-darwin");
        assert!(mac_arm64.datalayout().starts_with("e-m:o-"));

        let mac_x64 = TargetSpec::parse("x86_64-apple-darwin").unwrap();
        assert_eq!(mac_x64.arch, TargetArch::X86_64);
        assert_eq!(mac_x64.os, TargetOs::Macos);
        assert_eq!(mac_x64.triple(), "x86_64-apple-darwin");

        let lin_x64 = TargetSpec::parse("x86_64-unknown-linux-gnu").unwrap();
        assert_eq!(lin_x64.arch, TargetArch::X86_64);
        assert_eq!(lin_x64.os, TargetOs::Linux);
        assert_eq!(lin_x64.triple(), "x86_64-unknown-linux-gnu");

        let lin_arm64 = TargetSpec::parse("aarch64-unknown-linux-gnu").unwrap();
        assert_eq!(lin_arm64.arch, TargetArch::Arm64);
        assert_eq!(lin_arm64.os, TargetOs::Linux);
        assert_eq!(lin_arm64.triple(), "aarch64-unknown-linux-gnu");

        let wasi = TargetSpec::parse("wasm32-wasi").unwrap();
        assert_eq!(wasi.arch, TargetArch::Wasm32);
        assert_eq!(wasi.os, TargetOs::Wasi);
        assert_eq!(wasi.triple(), "wasm32-unknown-wasi");
        assert!(wasi.is_wasm());
        assert_eq!(wasi.family(), "wasm");

        assert_eq!(
            TargetSpec::parse("arm64").unwrap().with_os(TargetOs::Macos),
            mac_arm64
        );
        assert!(TargetSpec::parse("x86_64-bogus").is_none());
    }

    #[test]
    fn config_parsing_defaults_and_report() {
        assert_eq!(OptLevel::from_str("-O0"), Some(OptLevel::O0));
        assert_eq!(OptLevel::from_str("2"), Some(OptLevel::O2));
        assert_eq!(OptLevel::from_str("Os"), Some(OptLevel::Os));
        assert_eq!(OptLevel::from_str("-Oz"), Some(OptLevel::Oz));
        assert_eq!(OptLevel::from_str("fast"), Some(OptLevel::Ofast));
        assert_eq!(OptLevel::Ofast.llvm_numeric(), 3);
        assert!(OptLevel::Ofast.is_fast_math());
        assert!(OptLevel::Oz.is_minsize());
        assert!(OptLevel::Os.is_size());

        assert_eq!(LtoMode::from_str("thin"), Some(LtoMode::Thin));
        assert_eq!(LtoMode::from_str("full"), Some(LtoMode::Full));
        assert_eq!(LtoMode::from_str("none"), Some(LtoMode::None));

        let c_o3 = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        assert_eq!(c_o3.lto, LtoMode::Full);
        assert!(c_o3.auto_parallel);
        assert!(!c_o3.fast_math);
        assert_eq!(c_o3.parallel_threshold, 262_144);

        let c_wasm = OptConfig::for_level(OptLevel::O3, TargetArch::Wasm32);
        assert!(!c_wasm.auto_parallel);

        let c_ofast = OptConfig::for_level(OptLevel::Ofast, TargetArch::Arm64);
        assert!(c_ofast.fast_math);
        assert!(c_ofast.auto_parallel);

        let stats = OptStats {
            constants_folded: 7,
            ir_lines_before: 100,
            ir_lines_after: 60,
            ..Default::default()
        };
        let report = stats.format_report(&c_o3);
        assert!(report.contains("Demantoid Optimization Report"));
        assert!(report.contains("Constants folded:"));
        assert!(report.contains("-40.0%"));
    }

    #[test]
    fn o0_returns_minimal_analysis_and_zero_stats() {
        let src = r#"
module O0Test
def add(a: Int64, b: Int64) -> Int64
  a + b + 0
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O0, TargetArch::X86_64);
        let (_, analysis, stats) = optimize_program(&checked, &cfg);
        assert!(analysis.fn_info.is_empty());
        assert_eq!(stats.constants_folded, 0);
        assert_eq!(stats.algebraic_simplifications, 0);
    }

    #[test]
    fn constant_folding_negative_and_suffixes() {
        let src = r#"
module FoldTest

const BASE: Int64 = 10 + 5

def neg_result() -> Int64
  3 - 10
end

def double_neg() -> Int64
  -(3 - 10)
end

def suffix_u8() -> UInt8
  5_u8 + 3_u8
end

def bit_u8() -> UInt8
  0xFF_u8 & 0x0F_u8
end

def shift_u32() -> UInt32
  1_u32 << 4
end

def use_const() -> Int64
  BASE * 2
end

def shadowed_const(BASE: Int64) -> Int64
  BASE + 1
end

def string_fold() -> StrView
  "hello " + "world"
end

def bool_fold() -> Bool
  (!false && (3 < 5)) || false
end

def div_zero_safe(x: Int64) -> Int64
  if false
    10 / 0
  else
    x
  end
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
        let (opt, _, stats) = optimize_program(&checked, &cfg);

        assert!(stats.constants_folded >= 7);

        // Verify negative result is UnaryOp::Neg(IntLit("7")), NEVER IntLit("-7")!
        let neg_fn = find_fn(&opt.program, "neg_result").unwrap();
        let stmts = fn_body_stmts(neg_fn);
        assert_no_negative_int_lit_in_stmt(&stmts[0]);
        match &stmts[0].kind {
            StmtKind::Expr(Expr {
                kind:
                    ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr,
                    },
                ..
            }) => {
                assert!(matches!(&expr.kind, ExprKind::IntLit(s) if s == "7"));
            }
            other => panic!("expected UnaryOp::Neg(IntLit(\"7\")), got {other:?}"),
        }

        // -(3 - 10) => 7
        let dneg_fn = find_fn(&opt.program, "double_neg").unwrap();
        assert!(matches!(
            &fn_body_stmts(dneg_fn)[0].kind,
            StmtKind::Expr(Expr { kind: ExprKind::IntLit(s), .. }) if s == "7"
        ));

        // 5_u8 + 3_u8 => 8_u8
        let u8_fn = find_fn(&opt.program, "suffix_u8").unwrap();
        assert!(matches!(
            &fn_body_stmts(u8_fn)[0].kind,
            StmtKind::Expr(Expr { kind: ExprKind::IntLit(s), .. }) if s == "8_u8"
        ));

        // 0xFF_u8 & 0x0F_u8 => 15_u8
        let bit_fn = find_fn(&opt.program, "bit_u8").unwrap();
        assert!(matches!(
            &fn_body_stmts(bit_fn)[0].kind,
            StmtKind::Expr(Expr { kind: ExprKind::IntLit(s), .. }) if s == "15_u8"
        ));

        // 1_u32 << 4 => 16_u32
        let sh_fn = find_fn(&opt.program, "shift_u32").unwrap();
        assert!(matches!(
            &fn_body_stmts(sh_fn)[0].kind,
            StmtKind::Expr(Expr { kind: ExprKind::IntLit(s), .. }) if s == "16_u32"
        ));

        // BASE * 2 => 30
        let const_fn = find_fn(&opt.program, "use_const").unwrap();
        assert!(matches!(
            &fn_body_stmts(const_fn)[0].kind,
            StmtKind::Expr(Expr { kind: ExprKind::IntLit(s), .. }) if s == "30"
        ));

        // Shadowed param BASE must NOT be folded!
        let sh_const_fn = find_fn(&opt.program, "shadowed_const").unwrap();
        assert!(matches!(
            &fn_body_stmts(sh_const_fn)[0].kind,
            StmtKind::Expr(Expr { kind: ExprKind::Binary { .. }, .. })
        ));

        // "hello " + "world" => "hello world"
        let str_fn = find_fn(&opt.program, "string_fold").unwrap();
        assert!(matches!(
            &fn_body_stmts(str_fn)[0].kind,
            StmtKind::Expr(Expr { kind: ExprKind::StringLit(s), .. }) if s == "hello world"
        ));

        // (!false && (3 < 5)) || false => true
        let bool_fn = find_fn(&opt.program, "bool_fold").unwrap();
        assert!(matches!(
            &fn_body_stmts(bool_fn)[0].kind,
            StmtKind::Expr(Expr { kind: ExprKind::BoolLit(true), .. })
        ));
    }

    #[test]
    fn algebraic_simplification_and_const_prop() {
        let src = r#"
module AlgTest

def simp_int(x: Int64) -> Int64
  k = 1
  z = 0
  (x + z) * k
end

def simp_bool(a: Bool) -> Bool
  (true && a) || false
end

def keep_float(x: Float64) -> Float64
  x + 0.0
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
        let (opt, _, stats) = optimize_program(&checked, &cfg);

        assert!(stats.consts_propagated >= 2);
        assert!(stats.algebraic_simplifications >= 3);

        // `(x + z) * k` after prop & simp => `x`
        let f_int = find_fn(&opt.program, "simp_int").unwrap();
        let last = fn_body_stmts(f_int).last().unwrap();
        assert!(matches!(
            &last.kind,
            StmtKind::Expr(Expr { kind: ExprKind::Ident(n), .. }) if n == "x"
        ));

        // `(true && a) || false` => `a`
        let f_bool = find_fn(&opt.program, "simp_bool").unwrap();
        assert!(matches!(
            &fn_body_stmts(f_bool)[0].kind,
            StmtKind::Expr(Expr { kind: ExprKind::Ident(n), .. }) if n == "a"
        ));

        // Float64 `x + 0.0` must NOT be touched by integer algebraic rules
        let f_flt = find_fn(&opt.program, "keep_float").unwrap();
        assert!(matches!(
            &fn_body_stmts(f_flt)[0].kind,
            StmtKind::Expr(Expr { kind: ExprKind::Binary { op: BinOp::Add, .. }, .. })
        ));
    }

    #[test]
    fn dead_branches_and_unreachable_stmts() {
        let src = r#"
module DeadBranchTest

def pick(x: Int64) -> Int64
  while false
    x = x + 1
  end
  return 99 if false
  if false
    return 1
  elsif true
    return x + 1
  else
    return 2
  end
  dead_after = 123
  dead_after
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
        let (opt, _, stats) = optimize_program(&checked, &cfg);

        assert!(stats.dead_branches_removed >= 3);
        assert!(stats.dead_stmts_removed >= 2);

        let f = find_fn(&opt.program, "pick").unwrap();
        let stmts = fn_body_stmts(f);
        assert_eq!(stmts.len(), 1);
        assert!(matches!(
            stmts[0].kind,
            StmtKind::Return { guard: None, .. }
        ));
    }

    #[test]
    fn dead_function_elimination_respects_zero_arg_calls_and_drop() {
        let src = r#"
module DfeTest

struct Guard
  id: Int64
end

impl Drop for Guard
  def drop! -> Unit
    cleanup_zero_arg
  end
end

def cleanup_zero_arg -> Unit
  puts("dropped")
end

def live_helper(x: Int64) -> Int64
  x + 1
end

def totally_dead_one(x: Int64) -> Int64
  totally_dead_two(x)
end

def totally_dead_two(x: Int64) -> Int64
  x * 2
end

def main -> Int64
  g = Guard.new(id: 1)
  live_helper(41)
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
        let (opt, _, stats) = optimize_program(&checked, &cfg);

        assert_eq!(stats.dead_fns_eliminated, 2);
        assert!(find_fn(&opt.program, "main").is_some());
        assert!(find_fn(&opt.program, "live_helper").is_some());
        assert!(find_fn(&opt.program, "cleanup_zero_arg").is_some());
        assert!(find_fn(&opt.program, "totally_dead_one").is_none());
        assert!(find_fn(&opt.program, "totally_dead_two").is_none());
    }

    #[test]
    fn purity_willreturn_inline_noalias_and_parallel_analysis() {
        let src = r#"
module PurityTest

struct Vec2
  x: Int64
  y: Int64
end

impl Vec2
  def norm2 -> Int64
    @x * @x + @y * @y
  end
end

verified total def sq(x: Int64) -> Int64
  x * x
end

def sum_sq(a: Int64, b: Int64) -> Int64
  sq(a) + sq(b)
end

def read_arr(arr: Array[Int64]) -> Int64
  arr[0]
end

def logs_stuff(x: Int64) -> Int64
  puts("hi")
  x
end

def calls_impure(x: Int64) -> Int64
  logs_stuff(x)
end

def bump(mut x: Int64, mut y: Int64) -> Unit
  x += 1
  y += 2
end

def caller -> Unit
  a = 1
  b = 2
  bump(mut a, mut b)
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
        let (_, analysis, stats) = optimize_program(&checked, &cfg);

        let sq_info = &analysis.fn_info["sq"];
        assert_eq!(sq_info.purity, Purity::Pure);
        assert!(sq_info.will_return);
        assert_eq!(sq_info.inline_hint, InlineHint::AlwaysInline);
        assert!(sq_info.readonly_params.contains("x"));
        assert!(sq_info.can_internalize);

        assert_eq!(analysis.fn_info["sum_sq"].purity, Purity::Pure);
        assert!(analysis.fn_info["sum_sq"].will_return);

        assert_eq!(analysis.fn_info["Vec2::norm2"].purity, Purity::ReadOnly);
        assert_eq!(analysis.fn_info["read_arr"].purity, Purity::ReadOnly);
        assert_eq!(analysis.fn_info["logs_stuff"].purity, Purity::Impure);
        assert_eq!(analysis.fn_info["calls_impure"].purity, Purity::Impure);

        let bump_info = &analysis.fn_info["bump"];
        assert_eq!(bump_info.purity, Purity::Impure);
        assert!(bump_info.noalias_mut_params.contains("x"));
        assert!(bump_info.noalias_mut_params.contains("y"));
        assert!(stats.noalias_params_verified >= 2);
    }

    #[test]
    fn parallel_thread_scope_analysis_for_many_functions() {
        let mut src = String::from("module ManyFns\n");
        for i in 0..20 {
            src.push_str(&format!(
                "def f{i}(x: Int64) -> Int64\n  x + {i}\nend\n"
            ));
        }
        let checked = check_str(&src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
        let (_, analysis, stats) = optimize_program(&checked, &cfg);
        assert_eq!(analysis.fn_info.len(), 20);
        assert_eq!(stats.pure_fns_detected, 20);
    }

    #[test]
    fn tail_recursion_detection_strict_guards() {
        let src = r#"
module TailRecTest

def fact_acc(n: Int64, acc: Int64) -> Int64
  if n <= 1
    acc
  else
    fact_acc(n - 1, n * acc)
  end
end

def fib(n: Int64) -> Int64
  if n <= 1
    n
  else
    fib(n - 1) + fib(n - 2)
  end
end

def with_defer(n: Int64) -> Int64
  defer do
    puts("bye")
  end
  if n <= 0
    0
  else
    with_defer(n - 1)
  end
end

def with_ensures(n: Int64) -> res: Int64
  ensures res >= 0
  if n <= 0
    0
  else
    with_ensures(n - 1)
  end
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
        let (_, analysis, stats) = optimize_program(&checked, &cfg);

        assert!(analysis.fn_info["fact_acc"].tail_recursive);
        assert!(!analysis.fn_info["fib"].tail_recursive);
        assert!(!analysis.fn_info["with_defer"].tail_recursive);
        assert!(!analysis.fn_info["with_ensures"].tail_recursive);
        assert_eq!(stats.tail_calls_detected, 1);

        // When runtime_contracts is disabled, `with_ensures` becomes eligible for TCO!
        let mut cfg_no_c = cfg.clone();
        cfg_no_c.runtime_contracts = false;
        let (_, analysis2, _) = optimize_program(&checked, &cfg_no_c);
        assert!(analysis2.fn_info["with_ensures"].tail_recursive);
    }

    #[test]
    fn vectorizable_and_parallel_reduction_loop_detection() {
        let src = r#"
module LoopTest

def sum_i64(n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
    acc += i * i
    i += 1
  end
  acc
end

def dot_f64(a: Array[Float64], b: Array[Float64], n: Int64) -> Float64
  acc = 0.0
  i = 0
  while i < n
    term = a[i] * b[i]
    acc += term
    i += 1
  end
  acc
end

def impure_helper(x: Int64) -> Int64
  puts("side effect")
  x
end

def not_parallel_impure(n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
    acc += impure_helper(i)
    i += 1
  end
  acc
end
"#;
        let checked = check_str(src).expect("typecheck");

        // At O3 on x86_64, auto_parallel is enabled by default!
        let cfg_o3 = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        let (_, analysis, stats) = optimize_program(&checked, &cfg_o3);

        assert_eq!(stats.vector_loops_annotated, 2);
        assert_eq!(stats.parallel_loops_detected, 2);
        assert_eq!(analysis.parallel_loops.len(), 2);

        let ops: Vec<ReductionOp> = analysis
            .parallel_loops
            .values()
            .map(|p| p.reduction_op)
            .collect();
        assert!(ops.contains(&ReductionOp::AddI64));
        assert!(ops.contains(&ReductionOp::AddF64));

        // Verify `dot_f64` substituted `term` into `rhs_expr`
        let f64_loop = analysis
            .parallel_loops
            .values()
            .find(|p| p.reduction_op == ReductionOp::AddF64)
            .expect("f64 parallel loop");
        assert_eq!(f64_loop.induction_var, "i");
        assert_eq!(f64_loop.reduction_var, "acc");
        assert!(matches!(
            f64_loop.rhs_expr.kind,
            ExprKind::Binary { op: BinOp::Mul, .. }
        ));

        // At O2, auto_parallel is disabled, so vectorizable loops are still found, parallel_loops is empty.
        let cfg_o2 = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
        let (_, analysis_o2, _) = optimize_program(&checked, &cfg_o2);
        assert_eq!(analysis_o2.vectorizable_loops.len(), 2);
        assert!(analysis_o2.parallel_loops.is_empty());
    }

    #[test]
    fn edge_cases_i64_min_raii_proof_trusted_and_mul_reduction() {
        let src = r#"
module EdgeTest

def proof_and_raii(x: Int64) -> Int64
  proof do
    y = x + 1
  end
  if true
    local_val = x + 10
    puts("hi")
  end
  x
end

def trusted_fn(x: Int64) -> Int64
  trusted(reason: "test") do
    x + 1
  end
end

def mul_reduce(n: Int64) -> Int64
  prod = 1
  i = 1
  while i < n
    prod *= i
    i += 1
  end
  prod
end

def mul_reduce_f64(n: Int64) -> Float64
  prod = 1.0
  i = 1
  while i < n
    prod = prod * i.to_f64
    i += 1
  end
  prod
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        let (opt, analysis, stats) = optimize_program(&checked, &cfg);

        // `proof do ... end` stripped!
        let pr_fn = find_fn(&opt.program, "proof_and_raii").unwrap();
        let stmts = fn_body_stmts(pr_fn);
        assert!(!stmts.iter().any(|s| matches!(s.kind, StmtKind::Proof(_))));
        // `if true` with local binding `local_val = ...` MUST NOT be unsafely spliced!
        assert!(stmts
            .iter()
            .any(|s| matches!(s.kind, StmtKind::Expr(Expr { kind: ExprKind::If { .. }, .. }))));

        // TrustedBlock forces Impure + Normal inline hint
        assert_eq!(analysis.fn_info["trusted_fn"].purity, Purity::Impure);
        assert_eq!(analysis.fn_info["trusted_fn"].inline_hint, InlineHint::Normal);

        // MulI64 and MulF64 parallel reductions detected!
        let ops: Vec<ReductionOp> = analysis
            .parallel_loops
            .values()
            .map(|p| p.reduction_op)
            .collect();
        assert!(ops.contains(&ReductionOp::MulI64));
        assert!(ops.contains(&ReductionOp::MulF64));
        assert_eq!(stats.parallel_loops_detected, 2);

        // Ensure -i64::MIN is never folded into a negative IntLit
        let big_src = r#"
module BigLit
def min_safe -> Int64
  0 - 9223372036854775807 - 1
end
"#;
        let big_checked = check_str(big_src).expect("typecheck");
        let (big_opt, _, _) = optimize_program(&big_checked, &cfg);
        let mf = find_fn(&big_opt.program, "min_safe").unwrap();
        for s in fn_body_stmts(mf) {
            assert_no_negative_int_lit_in_stmt(s);
        }
    }

    #[test]
    fn opt_handles_new_syntax_folding_prop_and_mutation_safety() {
        let src = r#"
module NewSyntaxOpt

struct Pair
  a: Int64
  b: Int64
end

def with_default(x: Int64 = 10 + 20) -> Int64
  x
end

def fold_new_exprs(p: Pair, opt: Option[Int64]) -> Int64
  p2 = p with { a: 2 + 3 }
  _m = { "k" => 4 * 5 }
  arr = [1 + 2]
  _sp = [...arr, 3 + 4]
  _in_b = true && (p2.a in 0..10)
  v = opt or do
    6 + 7
  end
  v
end

def for_shadowing_safe -> Int64
  i = 100
  sum = 0
  for i in 0..5
    sum += i
  end
  sum + i
end

def mutation_blocks_const_prop(p: Pair, opt: Option[Int64]) -> Int64
  a = 1
  b = 2
  a, b = b, a

  c = 10
  { a: c } = p

  d = 5
  _x = opt or do
    d = 99
    0
  end

  e: Option[Int64] = None
  e ??= 7

  a + b + c + d
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
        let (opt, _, stats) = optimize_program(&checked, &cfg);

        assert!(stats.constants_folded >= 5);
        assert!(stats.algebraic_simplifications >= 1);

        // Default param `10 + 20` folded to `30`
        let wd = find_fn(&opt.program, "with_default").unwrap();
        if let Param::Regular {
            default: Some(def_e),
            ..
        } = &wd.params[0]
        {
            assert!(matches!(&def_e.kind, ExprKind::IntLit(s) if s == "30"));
        } else {
            panic!("expected folded default param");
        }

        // In `for_shadowing_safe`, loop body `sum += i` must NOT have `i` replaced by `100`!
        let fs = find_fn(&opt.program, "for_shadowing_safe").unwrap();
        let for_stmt = fn_body_stmts(fs)
            .iter()
            .find(|s| matches!(s.kind, StmtKind::For { .. }))
            .expect("for stmt");
        if let StmtKind::For { body, .. } = &for_stmt.kind {
            if let StmtKind::Assign { value, .. } = &body[0].kind {
                assert!(
                    matches!(&value.kind, ExprKind::Ident(n) if n == "i"),
                    "loop var `i` must NOT be replaced by outer const `100`, got {value:?}"
                );
            } else {
                panic!("expected assign in for body");
            }
        }

        // In `mutation_blocks_const_prop`, `a`, `b`, `c`, `d` were mutated via swap / destructure / or-block,
        // so the final `a + b + c + d` must NOT be folded to a constant!
        let mb = find_fn(&opt.program, "mutation_blocks_const_prop").unwrap();
        let last = fn_body_stmts(mb).last().unwrap();
        assert!(
            matches!(last.kind, StmtKind::Expr(Expr { kind: ExprKind::Binary { .. }, .. })),
            "mutated variables must not be wrongly const-propagated, got {last:?}"
        );
    }

    #[test]
    fn opt_dfe_and_analysis_for_new_syntax() {
        let src = r#"
module NewSyntaxDfeAndAnalysis

struct Cfg
  val: Int64
end

struct NamedCfg
  name: String
  val: Int64
end

def default_helper -> Int64
  42
end

def or_block_helper -> Int64
  7
end

def update_helper -> Int64
  9
end

def map_helper -> Int64
  11
end

def spread_helper -> Array[Int64]
  [1, 2]
end

def truly_dead -> Int64
  999
end

def uses_default(x: Int64 = default_helper()) -> Int64
  x
end

def pure_update(c: Cfg) -> Cfg
  c with { val: 10 }
end

def cloning_update(c: NamedCfg) -> NamedCfg
  c with { val: 10 }
end

def builds_map -> Map[String, Int64]
  { "a" => map_helper() }
end

def non_tail_in_or_block(n: Int64, opt: Option[Int64]) -> Int64
  if n <= 0
    return 0
  end
  v = opt or do
    non_tail_in_or_block(n - 1, None)
  end
  v + 1
end

def main -> Int64
  c = Cfg.new(val: 1)
  c2 = c with { val: update_helper() }
  _nc = cloning_update(NamedCfg.new(name: "x", val: 1))
  _m = builds_map()
  _sp = [...spread_helper(), 3]
  opt: Option[Int64] = None
  v = opt or do
    or_block_helper()
  end
  _pu = pure_update(c2)
  _nt = non_tail_in_or_block(1, None)
  uses_default() + v
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
        let (opt, analysis, stats) = optimize_program(&checked, &cfg);

        // DFE keeps every helper referenced by new syntax, and eliminates `truly_dead`!
        assert_eq!(stats.dead_fns_eliminated, 1);
        assert!(find_fn(&opt.program, "default_helper").is_some());
        assert!(find_fn(&opt.program, "or_block_helper").is_some());
        assert!(find_fn(&opt.program, "update_helper").is_some());
        assert!(find_fn(&opt.program, "map_helper").is_some());
        assert!(find_fn(&opt.program, "spread_helper").is_some());
        assert!(find_fn(&opt.program, "truly_dead").is_none());

        // Analysis checks:
        assert_eq!(analysis.fn_info["pure_update"].purity, Purity::ReadOnly);
        assert_eq!(analysis.fn_info["cloning_update"].purity, Purity::Impure);
        assert_eq!(analysis.fn_info["builds_map"].purity, Purity::Impure);
        assert!(!analysis.fn_info["non_tail_in_or_block"].tail_recursive);
    }

    #[test]
    fn regression_const_shadowing_elsif_true_and_unit_dead_branch() {
        let src = r#"
module ShadowOptTest

const VAL: Int64 = 999

def if_let_shadows_const(opt: Option[Int64]) -> Int64
  if VAL = opt
    VAL
  else
    0
  end
end

def elsif_true_promotes_to_else(c: Bool) -> Int64
  if c
    1
  elsif true
    2
  else
    3
  end
end

def unit_trailing_dead_if -> Unit
  if false
    puts("never")
  end
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
        let (opt, _, stats) = optimize_program(&checked, &cfg);

        // `if Some(VAL) = opt` MUST NOT fold `VAL` inside `then_branch` to `999`!
        let f_let = find_fn(&opt.program, "if_let_shadows_const").unwrap();
        let stmts = fn_body_stmts(f_let);
        match &stmts[0].kind {
            StmtKind::Expr(Expr {
                kind: ExprKind::If { then_branch, .. },
                ..
            }) => {
                assert!(
                    matches!(
                        &then_branch[0].kind,
                        StmtKind::Expr(Expr { kind: ExprKind::Ident(n), .. }) if n == "VAL"
                    ),
                    "expected shadowed Ident(\"VAL\"), got {:?}",
                    then_branch[0]
                );
            }
            other => panic!("expected If expr, got {other:?}"),
        }

        // `if c { 1 } elsif true { 2 } else { 3 }` promotes `elsif true` into `else_branch = Some([2])`!
        let f_el = find_fn(&opt.program, "elsif_true_promotes_to_else").unwrap();
        match &fn_body_stmts(f_el)[0].kind {
            StmtKind::Expr(Expr {
                kind:
                    ExprKind::If {
                        elsifs,
                        else_branch,
                        ..
                    },
                ..
            }) => {
                assert!(elsifs.is_empty(), "elsif true should be promoted to else");
                assert!(else_branch.is_some(), "else_branch must be preserved");
            }
            other => panic!("expected If expr, got {other:?}"),
        }

        // Trailing `if false` in `-> Unit` function is removed because `Unit` resolves to `Ty::Unit`.
        let f_u = find_fn(&opt.program, "unit_trailing_dead_if").unwrap();
        assert!(fn_body_stmts(f_u).is_empty());
        assert!(stats.dead_branches_removed >= 2);
    }

    #[test]
    fn regression_purity_user_overrides_contracts_noalias_and_parallel_guards() {
        let src = r#"
module SoundnessAudit

struct Logger
  count: Int64
end

impl Logger
  def len -> Int64
    puts("side effect in len")
    @count
  end
end

def log(x: Int64) -> Int64
  puts("logging")
  x
end

def calls_user_log(x: Int64) -> Int64
  log(x)
end

def calls_logger_len(l: Logger) -> Int64
  l.len
end

def with_rt_contract(x: Int64) -> Int64
  requires x > 0
  x * 2
end

def calls_contracted(x: Int64) -> Int64
  with_rt_contract(x)
end

def unwraps_opt(o: Option[Int64]) -> Int64
  o.unwrap
end

def div_fn(a: Int64, b: Int64) -> Int64
  a / b
end

def inner_bump(mut a: Int64, mut b: Int64) -> Unit
  a += 1
  b += 2
end

def outer_bump(mut x: Int64, mut y: Int64) -> Unit
  inner_bump(mut x, mut y)
end

def named_bump(mut p: Int64, mut q: Int64) -> Unit
  p += 1
  q += 1
end

def alias_caller -> Unit
  a = 10
  b = 20
  outer_bump(mut a, mut b)
  named_bump(q: mut a, p: mut b)
end

def outer_mut_in_nested_while(cond: Bool, n: Int64) -> Int64
  escaped = 0
  acc = 0
  if cond
    i = 0
    while i < n
      escaped = i * 2
      acc += escaped
      i += 1
    end
  end
  acc + escaped
end

def impure_in_if_rhs(n: Int64) -> Int64
  outer = 0
  acc = 0
  i = 0
  while i < n
    acc += if i > 5
      outer = i
      1
    else
      0
    end
    i += 1
  end
  acc + outer
end

def pure_if_rhs_parallel(n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
    t = i * 2
    acc += if t > 10
      t
    else
      1
    end
    i += 1
  end
  acc
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        let (_, analysis, _) = optimize_program(&checked, &cfg);

        // User-defined `log` and `Logger::len` must NOT be falsely shadowed by pure/readonly builtins!
        assert_eq!(analysis.fn_info["log"].purity, Purity::Impure);
        assert_eq!(analysis.fn_info["calls_user_log"].purity, Purity::Impure);
        assert_eq!(analysis.fn_info["calls_logger_len"].purity, Purity::Impure);

        // Runtime-contracted function & its caller must be Impure (contracts print & abort).
        assert_eq!(analysis.fn_info["with_rt_contract"].purity, Purity::Impure);
        assert_eq!(analysis.fn_info["calls_contracted"].purity, Purity::Impure);

        // `.unwrap` traps and is Impure / not will_return; integer division is not will_return.
        assert_eq!(analysis.fn_info["unwraps_opt"].purity, Purity::Impure);
        assert!(!analysis.fn_info["unwraps_opt"].will_return);
        assert!(!analysis.fn_info["div_fn"].will_return);

        // Disjoint calls preserve `noalias` (including named args), while aliased calls
        // (tested directly on AST below as defense-in-depth) strip `noalias` interprocedurally.
        assert_eq!(analysis.fn_info["outer_bump"].noalias_mut_params.len(), 2);
        assert_eq!(analysis.fn_info["inner_bump"].noalias_mut_params.len(), 2);
        assert_eq!(analysis.fn_info["named_bump"].noalias_mut_params.len(), 2);

        // Defense-in-depth: construct an AST where `alias_caller` aliases `mut v` across
        // both positional forwarding (`outer_bump` -> `inner_bump`) and swapped named args (`named_bump`).
        let mut aliased = checked.clone();
        let aliased_prog = demantoid_parser::parse_str(
            r#"
module AliasTest
def inner_bump(mut a: Int64, mut b: Int64) -> Unit
  a += 1
  b += 2
end
def outer_bump(mut x: Int64, mut y: Int64) -> Unit
  inner_bump(mut x, mut y)
end
def named_bump(mut p: Int64, mut q: Int64) -> Unit
  p += 1
  q += 1
end
def alias_caller -> Unit
  v = 10
  outer_bump(mut v, mut v)
  named_bump(q: mut v, p: mut v)
end
"#,
        )
        .expect("parse aliased");
        aliased.program = aliased_prog;
        let (_, aliased_analysis, _) = optimize_program(&aliased, &cfg);
        assert!(aliased_analysis.fn_info["outer_bump"].noalias_mut_params.is_empty());
        assert!(aliased_analysis.fn_info["inner_bump"].noalias_mut_params.is_empty());
        assert!(aliased_analysis.fn_info["named_bump"].noalias_mut_params.is_empty());

        // Loops that mutate outer variables (`escaped` or `outer` inside `if`) must NOT be parallelized,
        // while `pure_if_rhs_parallel` IS safely parallelized with `t` substituted inside `If`!
        assert_eq!(analysis.parallel_loops.len(), 1);
        let par = analysis.parallel_loops.values().next().unwrap();
        assert_eq!(par.reduction_var, "acc");
        assert!(matches!(par.rhs_expr.kind, ExprKind::If { .. }));
        // Verify `t` was substituted inside the `If` expr (no dangling `t` ident)!
        let debug_str = format!("{:?}", par.rhs_expr);
        assert!(
            !debug_str.contains("Ident(\"t\")"),
            "loop-local `t` must be substituted inside If rhs_expr: {debug_str}"
        );
    }

    #[test]
    fn int_range_bound_llvm_range_and_overflow_soundness() {
        // PositiveU64: UInt64 where self > 0 -> [1, u64::MAX] -> modular [1, 0)
        let mut pos_u64 = IntRangeBound::full(64, true);
        pos_u64.apply_cmp(BinOp::Gt, 0);
        assert_eq!(pos_u64.to_llvm_range(), Some((64, 1, 0)));
        assert_eq!(pos_u64.eval_cmp_const(BinOp::Eq, 0), Some(false));
        assert_eq!(pos_u64.eval_cmp_const(BinOp::Gt, 0), Some(true));
        assert_eq!(pos_u64.eval_cmp_const(BinOp::Gt, 1), None);

        // BasisPoints: UInt64 where self <= 10_000 -> [0, 10000] -> [0, 10001)
        let mut bps = IntRangeBound::full(64, true);
        bps.apply_cmp(BinOp::Le, 10_000);
        assert_eq!(bps.to_llvm_range(), Some((64, 0, 10_001)));
        assert_eq!(bps.eval_cmp_const(BinOp::Gt, 10_000), Some(false));
        assert_eq!(bps.eval_cmp_const(BinOp::Le, 10_000), Some(true));
        assert_eq!(bps.eval_cmp_const(BinOp::Gt, 5_000), None);
        // bps + 1 and bps * 2 cannot overflow unsigned!
        let one_u64 = IntRangeBound::exact(64, true, 1);
        let two_u64 = IntRangeBound::exact(64, true, 2);
        assert_eq!(bps.add_no_overflow(&one_u64), (false, true));
        assert_eq!(bps.mul_no_overflow(&two_u64), (false, true));

        // NonZeroI64: Int64 where self != 0 -> modular [1, 0)
        let mut nz_i64 = IntRangeBound::full(64, false);
        nz_i64.apply_cmp(BinOp::Ne, 0);
        assert_eq!(nz_i64.to_llvm_range(), Some((64, 1, 0)));
        assert_eq!(nz_i64.eval_cmp_const(BinOp::Eq, 0), Some(false));
        assert_eq!(nz_i64.eval_cmp_const(BinOp::Ne, 0), Some(true));
        assert_eq!(nz_i64.eval_cmp_const(BinOp::Gt, 0), None);

        // Positive signed Int64: self >= 1 -> [1, i64::MIN)
        let mut pos_i64 = IntRangeBound::full(64, false);
        pos_i64.apply_cmp(BinOp::Ge, 1);
        assert_eq!(pos_i64.to_llvm_range(), Some((64, 1, i64::MIN)));

        // Full set or empty set MUST NEVER emit a range (lo == hi is illegal in LLVM!)
        let full_i64 = IntRangeBound::full(64, false);
        assert_eq!(full_i64.to_llvm_range(), None);
        let mut empty = IntRangeBound::full(64, false);
        empty.apply_cmp(BinOp::Gt, 10);
        empty.apply_cmp(BinOp::Lt, 5);
        assert!(empty.is_empty());
        assert_eq!(empty.to_llvm_range(), None);
        assert_eq!(empty.eval_cmp_const(BinOp::Eq, 0), None);

        // Unbounded Int64 + Int64 MUST NOT claim nsw/nuw!
        assert_eq!(full_i64.add_no_overflow(&full_i64), (false, false));
        assert_eq!(full_i64.mul_no_overflow(&full_i64), (false, false));
    }

    #[test]
    fn verification_fact_extraction_and_refinement_dead_branch_soundness() {
        let src = r#"
module VerifyFactsTest
  no_alloc

type PositiveU64 = UInt64 where self > 0
type BasisPoints = UInt64 where self <= 10_000

struct Counter
  val: Int64
  limit: Int64
  invariant @val >= 0 && @val <= @limit
  invariant forall i in 0..10: i >= 0
end

impl Counter
  def make(limit: Int64) -> Counter
    Counter.new(val: 0, limit: limit)
  end

  verified total def current -> res: Int64
    ensures res >= 0
    @val
  end
end

verified total def check_refined(x: PositiveU64, bps: BasisPoints, y: Int64 where 10 <= y <= 20) -> res: UInt64
  ensures res >= 1
  if x == 0
    return 999_u64
  end
  if bps > 10_000_u64
    return 888_u64
  end
  if y < 10
    return 777_u64
  end
  x
end

verified def mutated_param_stays_sound(x: PositiveU64) -> UInt64
  x = 0_u64
  if x == 0_u64
    1_u64
  else
    2_u64
  end
end

def unverified_keeps_checks(x: PositiveU64) -> UInt64
  requires x > 0_u64
  if x == 0_u64
    return 999_u64
  end
  x
end

verified total def verified_sum(n: Int64) -> res: Int64
  requires n >= 0
  ensures res >= 0
  acc = 0
  i = 0
  while i < n
    invariant i >= 0 && i <= n
    decreases n - i
    acc += i
    i += 1
  end
  acc
end

def main -> Int64
  c = Counter.make(100)
  _v = c.current
  _r = check_refined(5_u64, 250_u64, 15)
  _m = mutated_param_stays_sound(5_u64)
  _u = unverified_keeps_checks(5_u64)
  _s = verified_sum(10)
  0
end
"#;
        let checked = check_str(src).expect("typecheck");
        let mut cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        cfg.runtime_contracts = false;
        let (opt, analysis, stats) = optimize_program(&checked, &cfg);

        // 1. no_alloc / nofree / nosync propagation
        let cr_info = &analysis.fn_info["check_refined"];
        assert!(cr_info.is_verified);
        assert!(cr_info.is_no_alloc);
        assert!(cr_info.is_nofree);
        assert!(cr_info.is_nosync);
        assert!(cr_info.will_return);
        assert!(stats.nofree_fns_detected >= 4);

        // 2. Refined parameter & return bounds extracted
        assert_eq!(cr_info.param_bounds["x"].to_llvm_range(), Some((64, 1, 0)));
        assert_eq!(
            cr_info.param_bounds["bps"].to_llvm_range(),
            Some((64, 0, 10_001))
        );
        assert_eq!(cr_info.param_bounds["y"].to_llvm_range(), Some((64, 10, 21)));
        assert_eq!(
            cr_info.ret_bound.as_ref().and_then(|b| b.to_llvm_range()),
            Some((64, 1, 0))
        );

        // 3. Struct invariants filtered (safe invariant kept, `forall` dropped!)
        let invs = &analysis.struct_invariants["Counter"];
        assert_eq!(invs.len(), 2); // `@val >= 0` and `@val <= @limit` (split from `&&`, forall excluded)

        // 4. `self_nonnull` true for instance method `Counter::current`, false for static `Counter::make`!
        assert!(analysis.fn_info["Counter::current"].self_nonnull);
        assert!(!analysis.fn_info["Counter::make"].self_nonnull);

        // 5. Verified `while` loop with `invariant`/`decreases` recognized!
        assert!(stats.verified_while_loops >= 1);
        assert!(!analysis.verified_bounded_while_loops.is_empty());
        assert!(!analysis.non_wrapping_inc_spans.is_empty());

        // 6. Dead branches elided in `check_refined`!
        assert!(stats.verified_elided_checks >= 3);
        let cr_fn = find_fn(&opt.program, "check_refined").unwrap();
        let cr_stmts = fn_body_stmts(cr_fn);
        assert_eq!(cr_stmts.len(), 1, "all 3 dead branches should be eliminated");

        // 7. Negative soundness: `mutated_param_stays_sound` MUST NOT use entry bound on mutated `x`!
        //    (x is assigned 0_u64, so constant propagation folds `0 == 0` -> `true` -> `1_u64`, NOT `2_u64`!)
        let mut_fn = find_fn(&opt.program, "mutated_param_stays_sound").unwrap();
        let mut_debug = format!("{:?}", fn_body_stmts(mut_fn));
        assert!(
            mut_debug.contains("\"1_u64\""),
            "mutated param must fold to 1_u64, got {mut_debug}"
        );

        // 8. Negative soundness: unverified function MUST NOT have its check elided!
        let unv_fn = find_fn(&opt.program, "unverified_keeps_checks").unwrap();
        assert!(
            fn_body_stmts(unv_fn).len() >= 2,
            "unverified function must keep its `if x == 0` branch"
        );
        assert!(analysis.fn_info["unverified_keeps_checks"]
            .param_bounds
            .is_empty());

        // 9. Negative soundness: with `runtime_contracts = true`, `check_refined` MUST NOT elide checks!
        let cfg_rt = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        let (opt_rt, _, stats_rt) = optimize_program(&checked, &cfg_rt);
        assert_eq!(stats_rt.verified_elided_checks, 0);
        let cr_fn_rt = find_fn(&opt_rt.program, "check_refined").unwrap();
        assert!(fn_body_stmts(cr_fn_rt).len() >= 4);
    }

    #[test]
    fn regression_opt_review_soundness() {
        let src = r#"
module OptSoundnessReg

struct Guard
  fd: Int64
end

impl Drop for Guard
  def drop!
    puts("drop")
  end
end

struct Boxed
  val: Int64
end

impl Boxed
  def bump_both(mut a: Boxed, mut b: Int64)
    a.val += 1
    b += 1
  end

  def alias_self_field!
    bump_both(mut self, mut @val)
  end
end

def take_guard(take g: Guard) -> Int64
  g.fd
end

def mutate_via_shl(mut sb: String)
  sb << "hi"
end

def mutate_paren_free(arr: Array[Int64])
  arr.clear!
end

def addr_of_not_const_prop -> Int64
  x = 42
  p = Mem.addr_of(x)
  Mem.volatile_write_u64(p, 99_u64)
  x
end

trusted(reason: "might loop") total def trusted_inf -> Int64
  while true
    0
  end
  0
end

def main -> Int64
  g = Guard.new(fd: 7)
  _a = take_guard(take g)
  mut sb = String.new
  mutate_via_shl(mut sb)
  arr: Array[Int64] = [1, 2]
  mutate_paren_free(arr)
  _b = addr_of_not_const_prop
  _c = trusted_inf
  mut bx = Boxed.new(val: 1)
  bx.alias_self_field!
  0
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        let (opt, analysis, _) = optimize_program(&checked, &cfg);

        // C1: `sb << "hi"` and `arr.clear!` MUST disqualify Borrow param from `readonly_params`!
        assert!(!analysis.fn_info["mutate_via_shl"].readonly_params.contains("sb"));
        assert!(!analysis.fn_info["mutate_paren_free"].readonly_params.contains("arr"));

        // C2: `take_guard` taking a droppable `impl Drop` struct MUST NOT be `nofree` or `nosync` or `Pure`!
        let tg = &analysis.fn_info["take_guard"];
        assert!(!tg.is_nofree, "Take droppable param must NOT be nofree");
        assert!(!tg.is_nosync, "Take Drop param must NOT be nosync");
        assert_eq!(tg.purity, Purity::Impure);

        // H8: `Mem.addr_of(x)` must NOT constant-propagate `x` into `42`!
        let addr_fn = find_fn(&opt.program, "addr_of_not_const_prop").unwrap();
        let addr_dbg = format!("{:?}", fn_body_stmts(addr_fn));
        assert!(
            addr_dbg.contains("Ident(\"x\")"),
            "Mem.addr_of(x) must preserve local `x`, got: {addr_dbg}"
        );

        // H10: `trusted total def` MUST NOT be marked `will_return`!
        assert!(!analysis.fn_info["trusted_inf"].will_return);

        // C7: `bump_both(mut self, mut @val)` aliases `self` and `@val` -> `a` and `b` MUST NOT be `noalias`!
        assert!(
            !analysis.fn_info["Boxed::bump_both"]
                .noalias_mut_params
                .contains("a")
        );
        assert!(
            !analysis.fn_info["Boxed::bump_both"]
                .noalias_mut_params
                .contains("b")
        );

        // H11: Narrow-width `255_u8 << 4` must NOT fold to 4080!
        let narrow_expr = demantoid_parser::parse_str("module M\ndef f -> UInt8 = 255_u8 << 4\n")
            .unwrap();
        if let ItemKind::Fn(f) = &narrow_expr.items[0].kind {
            if let Some(FnBody::Expr(e)) = &f.body {
                assert_eq!(
                    crate::analysis::eval_const_i128(e, &std::collections::HashMap::new()),
                    None,
                    "255_u8 << 4 overflows u8 and must not fold to 4080"
                );
            }
        }
    }

    #[test]
    fn interprocedural_readonly_params_and_match_pattern_purity() {
        let src = r#"
module Wave4Opt
enum Expr = Lit(Int64) | Add(Int32, Int32)

def eval_expr(arena: Array[Expr], idx: Int32) -> Int64
  match arena[idx.to_i64]
    when Expr::Lit(v)
      v
    when Expr::Add(a, b)
      eval_expr(arena, a) + eval_expr(arena, b)
  end
end

def mutate_inner(a: Array[Int64])
  a.clear!
end

def forward_to_mutator(a: Array[Int64])
  mutate_inner(a)
end

def main -> Int64
  mut arena = Array[Expr].with_capacity(4_u64)
  arena.push!(Expr::Lit(10))
  arena.push!(Expr::Lit(32))
  arena.push!(Expr::Add(0_i32, 1_i32))
  r = eval_expr(arena, 2_i32)
  arr: Array[Int64] = [1, 2]
  forward_to_mutator(arr)
  r
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        let (_, analysis, _) = optimize_program(&checked, &cfg);

        // Recursive `eval_expr` only reads `arena` and binds pattern locals `v`, `a`, `b`:
        // MUST preserve `readonly_params`, `Purity::ReadOnly`, `is_nofree`, and `is_nosync`!
        let ev = &analysis.fn_info["eval_expr"];
        assert!(ev.readonly_params.contains("arena"));
        assert_eq!(ev.purity, Purity::ReadOnly);
        assert!(ev.is_nofree);
        assert!(ev.is_nosync);

        // Forwarding a borrowed param to a callee that mutates it MUST disqualify `readonly_params`!
        assert!(!analysis.fn_info["mutate_inner"].readonly_params.contains("a"));
        assert!(!analysis.fn_info["forward_to_mutator"].readonly_params.contains("a"));
    }

    fn count_nsw_incs_in_fn(prog: &Program, fn_name: &str, spans: &std::collections::HashSet<Span>) -> usize {
        fn count_stmts(stmts: &[Stmt], spans: &std::collections::HashSet<Span>) -> usize {
            let mut n = 0usize;
            for s in stmts {
                if spans.contains(&s.span) {
                    n += 1;
                }
                match &s.kind {
                    StmtKind::While { body, .. } | StmtKind::For { body, .. } | StmtKind::Defer(body) => {
                        n += count_stmts(body, spans);
                    }
                    StmtKind::Expr(e) => n += count_expr(e, spans),
                    _ => {}
                }
            }
            n
        }
        fn count_expr(e: &Expr, spans: &std::collections::HashSet<Span>) -> usize {
            match &e.kind {
                ExprKind::If {
                    then_branch,
                    elsifs,
                    else_branch,
                    ..
                } => {
                    let mut n = count_stmts(then_branch, spans);
                    for (_, b) in elsifs {
                        n += count_stmts(b, spans);
                    }
                    if let Some(eb) = else_branch {
                        n += count_stmts(eb, spans);
                    }
                    n
                }
                ExprKind::Match { arms, .. } => {
                    arms.iter().map(|a| count_stmts(&a.body, spans)).sum()
                }
                _ => 0,
            }
        }
        let f = find_fn(prog, fn_name).unwrap_or_else(|| panic!("missing fn {fn_name}"));
        count_stmts(fn_body_stmts(f), spans)
    }

    #[test]
    fn generalized_non_wrapping_inc_spans_positive_and_negative_soundness() {
        let src = r#"
module Wave5NswTest

# --- POSITIVE CASES ---

# 1. `<=` loop with constant local bound (sieve main pattern)
def le_const_bound -> Int64
  limit = 10_000
  acc = 0
  i = 0
  while i <= limit
    acc += i
    i += 1
  end
  acc
end

# 2. `<=` loop with verified contract bound
verified def le_verified_bound(limit: Int64) -> Int64
  requires limit >= 0 && limit < 1_000_000
  acc = 0
  i = 0
  while i <= limit
    acc += i
    i += 1
  end
  acc
end

# 3. `<=` loop with arbitrary limit, proven safe by unconditional `arr[i]` before `i += 1` (sieve pattern)
def le_array_indexed(limit: Int64, mut arr: Array[UInt8]) -> Int64
  i = 0
  while i <= limit
    arr[i] = 1_u8
    i += 1
  end
  i
end

# 4. Constant non-unit stride `i += 8` with constant local bound (crc32_bitops pattern)
def stride8_const_bound(buf: Array[UInt8]) -> Int64
  buf_len = 1024
  acc = 0
  i = 0
  while i < buf_len
    acc += buf[i].to_i64
    i += 8
  end
  acc
end

# 5. Base64 pattern: `while i + 3 <= len` with `i += 3` and `o += 4` proven by `src[i..i+2]` & `dst[o..o+3]`
def base64_strides(src: Array[UInt8], mut dst: Array[UInt8]) -> Int64
  len = src.len
  i = 0
  o = 0
  while i + 3 <= len
    v = src[i].to_i64 + src[i + 1].to_i64 + src[i + 2].to_i64
    dst[o] = (v & 255).to_u8
    dst[o + 1] = 0_u8
    dst[o + 2] = 0_u8
    dst[o + 3] = 0_u8
    i += 3
    o += 4
  end
  o
end

# 6. `while i + 4 <= limit` with bounded constant limit (no array indexing needed)
def plus_const_le_bounded -> Int64
  limit = 4096
  acc = 0
  i = 0
  while i + 4 <= limit
    acc += i
    i += 4
  end
  acc
end

# 7. Multi-latch / conditional increments (mergesort + state_machine patterns)
def mergesort_multi_latch(src: Array[Int64], mut dst: Array[Int64], mid: Int64, right: Int64) -> Int64
  i = 0
  j = mid
  k = 0
  while i < mid && j < right
    if src[i] <= src[j]
      dst[k] = src[i]
      i += 1
    else
      dst[k] = src[j]
      j += 1
    end
    k += 1
  end
  k
end

def state_machine_multi_latch(buf: Array[UInt8]) -> Int64
  total_len = 1024
  count = 0
  i = 0
  while i < total_len
    c = buf[i]
    if c == 32_u8
      i += 1
      next
    end
    if c == 92_u8 && i + 1 < total_len
      i += 2
    elsif c == 47_u8
      i += 1
      while i < total_len && buf[i] != 10_u8
        i += 1
      end
    else
      i += 1
    end
    count += 1
  end
  count
end

# --- NEGATIVE SOUNDNESS CASES (MUST NOT BE MARKED `nsw`!) ---

# N1. Unbounded `while i <= limit` with NO array index: if `limit == Int64::MAX`, `i += 1` wraps!
def neg_le_unbounded(limit: Int64) -> Int64
  acc = 0
  i = 0
  while i <= limit
    acc += i
    i += 1
  end
  acc
end

# N2. Unbounded `while i < n` with stride 8 and NO array index: if `n == Int64::MAX`, `i += 8` wraps!
def neg_stride8_unbounded(n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
    acc += i
    i += 8
  end
  acc
end

# N3. Double increment in unbounded `while i < n`: 1st `i += 1` is safe, 2nd `i += 1` can wrap!
def neg_double_inc_unbounded(n: Int64) -> Int64
  i = 0
  while i < n
    i += 1
    i += 1
  end
  i
end

# N4. Arbitrary reassignment before `i += 1`: `i` may be `Int64::MAX`!
def neg_reassigned_before_inc(n: Int64, other: Int64) -> Int64
  i = 0
  while i < n
    i = other
    i += 1
  end
  i
end

# N5. Runtime variable step: `i += step` can overflow!
def neg_runtime_step(n: Int64, step: Int64) -> Int64
  i = 0
  while i < n
    i += step
  end
  i
end

# N6. Unbounded `while i + 3 <= n` with NO array index: if `n == Int64::MAX`, `i + 3` wraps!
def neg_plus_const_unbounded(n: Int64) -> Int64
  acc = 0
  i = 0
  while i + 3 <= n
    acc += i
    i += 3
  end
  acc
end
"#;
        let checked = check_str(src).expect("typecheck");
        let mut cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        cfg.runtime_contracts = false;
        let (opt, analysis, _) = optimize_program(&checked, &cfg);
        let spans = &analysis.non_wrapping_inc_spans;

        // Positive assertions
        assert_eq!(count_nsw_incs_in_fn(&opt.program, "le_const_bound", spans), 1);
        assert_eq!(count_nsw_incs_in_fn(&opt.program, "le_verified_bound", spans), 1);
        assert_eq!(count_nsw_incs_in_fn(&opt.program, "le_array_indexed", spans), 1);
        assert_eq!(count_nsw_incs_in_fn(&opt.program, "stride8_const_bound", spans), 1);
        assert_eq!(
            count_nsw_incs_in_fn(&opt.program, "base64_strides", spans),
            2,
            "both `i += 3` and `o += 4` should be proven non-wrapping"
        );
        assert_eq!(
            count_nsw_incs_in_fn(&opt.program, "plus_const_le_bounded", spans),
            1
        );
        assert_eq!(
            count_nsw_incs_in_fn(&opt.program, "mergesort_multi_latch", spans),
            3,
            "all 3 increments (`i += 1`, `j += 1`, `k += 1`) should be proven non-wrapping"
        );
        assert_eq!(
            count_nsw_incs_in_fn(&opt.program, "state_machine_multi_latch", spans),
            5,
            "all 5 `i` increments (including nested `while` and `i += 2`) should be proven non-wrapping"
        );

        // Negative soundness assertions
        assert_eq!(
            count_nsw_incs_in_fn(&opt.program, "neg_le_unbounded", spans),
            0,
            "unbounded `while i <= limit` MUST NOT mark `i += 1` nsw"
        );
        assert_eq!(
            count_nsw_incs_in_fn(&opt.program, "neg_stride8_unbounded", spans),
            0,
            "unbounded `while i < n` with `i += 8` MUST NOT mark nsw"
        );
        assert_eq!(
            count_nsw_incs_in_fn(&opt.program, "neg_double_inc_unbounded", spans),
            1,
            "only the 1st `i += 1` is safe; the 2nd `i += 1` MUST NOT be marked nsw"
        );
        assert_eq!(
            count_nsw_incs_in_fn(&opt.program, "neg_reassigned_before_inc", spans),
            0,
            "reassigned `i = other; i += 1` MUST NOT be marked nsw"
        );
        assert_eq!(
            count_nsw_incs_in_fn(&opt.program, "neg_runtime_step", spans),
            0,
            "runtime `i += step` MUST NOT be marked nsw"
        );
        assert_eq!(
            count_nsw_incs_in_fn(&opt.program, "neg_plus_const_unbounded", spans),
            0,
            "unbounded `while i + 3 <= n` without array index MUST NOT mark `i += 3` nsw"
        );
    }

    #[test]
    fn noalias_self_copy_mono_and_non_capturing_params_soundness() {
        let src = r#"
module Wave5AliasCaptureTest

extern_spec("c_ext")
  def c_sink(p: Array[Int64]) -> Int64
end

struct Vec2
  x: Int64
  y: Int64
end

impl Vec2
  def make(x: Int64, y: Int64) -> Vec2
    Vec2.new(x: x, y: y)
  end

  def norm2 -> Int64
    @x * @x + @y * @y
  end

  def scale!(k: Int64)
    @x *= k
    @y *= k
  end

  def add_disjoint!(other: Vec2)
    @x += other.x
    @y += other.y
  end

  def add_aliased!(other: Vec2)
    @x += other.x
    @y += other.y
  end

  def outer_aliased!(other: Vec2)
    self.inner_aliased!(other)
  end

  def inner_aliased!(other: Vec2)
    @x += other.x
  end

  def leak_self_addr -> RawPtr
    Mem.addr_of(self)
  end

  def call_clean_helper -> Int64
    self.norm2
  end

  def call_leaking_helper -> RawPtr
    self.leak_self_addr
  end
end

def sum_arr(a: Array[Int64]) -> Int64
  acc = 0
  i = 0
  while i < a.len
    acc += a[i]
    i += 1
  end
  acc
end

def push_val!(mut a: Array[Int64], v: Int64)
  a.push!(v)
end

def forward_clean(a: Array[Int64]) -> Int64
  sum_arr(a)
end

def capture_via_addr_of(mut x: Int64) -> RawPtr
  Mem.addr_of(mut x)
end

def capture_via_as_ptr(a: Array[Int64]) -> RawPtr
  a.as_ptr
end

def capture_via_ffi(a: Array[Int64]) -> Int64
  c_ext.c_sink(a)
end

def forward_to_ffi(a: Array[Int64]) -> Int64
  capture_via_ffi(a)
end

def raw_ptr_param(p: RawPtr) -> RawPtr
  p
end

trusted(reason: "unsafe") def trusted_fn(mut a: Array[Int64]) -> Int64
  a.len
end

def generic_swap[T](mut a: T, mut b: T)
  tmp = a
  a = b
  b = tmp
end

def main -> Int64
  mut v1 = Vec2.make(1, 2)
  mut v2 = Vec2.make(3, 4)
  _n = v1.norm2
  v1.scale!(2)
  v1.add_disjoint!(v2)
  v1.add_aliased!(v1)
  v1.outer_aliased!(v1)
  _c = v1.call_clean_helper
  _l = v1.call_leaking_helper

  mut arr = [1, 2, 3]
  _s = forward_clean(arr)
  push_val!(mut arr, 4)
  _p1 = capture_via_as_ptr(arr)
  _f = forward_to_ffi(arr)
  _t = trusted_fn(mut arr)

  mut x = 10
  mut y = 20
  generic_swap(mut x, mut y)
  _p2 = capture_via_addr_of(mut x)
  _p3 = raw_ptr_param(_p2)
  0
end
"#;
        let checked = check_str(src).expect("typecheck");
        let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        let (_, analysis, _) = optimize_program(&checked, &cfg);

        // 1. Static constructor: `self_nonnull`, `self_noalias`, `self_non_capturing` all false!
        let make_info = &analysis.fn_info["Vec2::make"];
        assert!(!make_info.self_nonnull);
        assert!(!make_info.self_noalias);
        assert!(!make_info.self_non_capturing);

        // 2. Clean instance methods: `self_noalias` and `self_non_capturing` true!
        let norm2 = &analysis.fn_info["Vec2::norm2"];
        assert!(norm2.self_nonnull);
        assert!(norm2.self_noalias);
        assert!(norm2.self_non_capturing);

        let scale = &analysis.fn_info["Vec2::scale!"];
        assert!(scale.self_noalias);
        assert!(scale.self_non_capturing);

        let add_disjoint = &analysis.fn_info["Vec2::add_disjoint!"];
        assert!(add_disjoint.self_noalias);
        assert!(add_disjoint.self_non_capturing);
        assert!(add_disjoint.is_param_non_capturing("other"));

        let clean_helper = &analysis.fn_info["Vec2::call_clean_helper"];
        assert!(clean_helper.self_noalias);
        assert!(clean_helper.self_non_capturing);

        // 3. Aliased mutating methods (direct + transitive): `self_noalias` MUST be false!
        assert!(!analysis.fn_info["Vec2::add_aliased!"].self_noalias);
        assert!(!analysis.fn_info["Vec2::outer_aliased!"].self_noalias);
        assert!(!analysis.fn_info["Vec2::inner_aliased!"].self_noalias);

        // 4. `Mem.addr_of(self)` (direct + interprocedural): `self_non_capturing` & `self_noalias` MUST be false!
        let leak_self = &analysis.fn_info["Vec2::leak_self_addr"];
        assert!(!leak_self.self_non_capturing);
        assert!(!leak_self.self_noalias);
        assert!(!analysis.fn_info["Vec2::call_leaking_helper"].self_non_capturing);

        // 5. Non-capturing params (positive): Borrow, Mut (with safe container `push!`), interprocedural clean forward.
        assert!(analysis.fn_info["sum_arr"].is_param_non_capturing("a"));
        assert!(analysis.fn_info["forward_clean"].is_param_non_capturing("a"));
        assert!(analysis.fn_info["push_val!"].is_param_non_capturing("a"));
        assert!(analysis.fn_info["push_val!"].is_mut_param_noalias("a"));

        // 6. Capturing params (negative): `Mem.addr_of`, `as_ptr`, `extern_spec`/FFI (direct + forwarded), `RawPtr`, `trusted`.
        assert!(!analysis.fn_info["capture_via_addr_of"].is_param_non_capturing("x"));
        assert!(!analysis.fn_info["capture_via_as_ptr"].is_param_non_capturing("a"));
        assert!(!analysis.fn_info["capture_via_ffi"].is_param_non_capturing("a"));
        assert!(!analysis.fn_info["forward_to_ffi"].is_param_non_capturing("a"));
        assert!(!analysis.fn_info["raw_ptr_param"].is_param_non_capturing("p"));
        assert!(!analysis.fn_info["trusted_fn"].is_param_non_capturing("a"));

        // 7. Generic `Copy`-monomorphized function: preserves `noalias_mut_params` and `non_capturing_params`!
        let swap_cm = analysis
            .copy_mono_fn_info
            .get("generic_swap")
            .expect("generic_swap copy_mono_fn_info");
        assert!(swap_cm.is_mut_param_noalias("a"));
        assert!(swap_cm.is_mut_param_noalias("b"));
        assert!(swap_cm.is_param_non_capturing("a"));
        assert!(swap_cm.is_param_non_capturing("b"));

        // 8. Defense-in-depth: aliased generic call strips `noalias_mut_params` in BOTH `fn_info` and `copy_mono_fn_info`!
        let mut aliased = checked.clone();
        aliased.program = demantoid_parser::parse_str(
            r#"
module GenericAlias
def generic_swap[T](mut a: T, mut b: T)
  tmp = a
  a = b
  b = tmp
end
def bad -> Unit
  mut x = 1
  generic_swap(mut x, mut x)
end
"#,
        )
        .expect("parse generic aliased");
        let (_, aliased_an, _) = optimize_program(&aliased, &cfg);
        assert!(aliased_an.fn_info["generic_swap"].noalias_mut_params.is_empty());
        assert!(aliased_an.copy_mono_fn_info["generic_swap"]
            .noalias_mut_params
            .is_empty());
    }

    #[test]
    fn wave7_stack_promotion_and_struct_field_bounds_analysis() {
        let src = r#"
module Wave7OptTest

type BasisPoints = Int64 where 0 <= self && self <= 10000

struct BoundedBox
  rate: BasisPoints
  count: Int64
  invariant @count >= 0 && @count < 256
end

def bump_elem!(mut arr: Array[Int64])
  arr[0] += 1
end

def sum_arr(arr: Array[Int64]) -> Int64
  arr[0] + arr[1]
end

def fannkuch_like(n: Int64) -> Int64
  mut perm = Array[Int64].with_capacity(n.to_u64)
  i = 0
  while i < n
    perm.push!(i)
    i += 1
  end
  perm[0] + perm[n - 1]
end

def escaping_arr -> Array[Int64]
  mut out = Array[Int64].with_capacity(4_u64)
  out.push!(1)
  out
end

def unbounded_push(k: Int64) -> Int64
  mut over = Array[Int64].with_capacity(2_u64)
  over.push!(1)
  over.push!(2)
  over.push!(3)
  mut dyn_arr = Array[Int64].with_capacity(4_u64)
  i = 0
  while i < k
    dyn_arr.push!(i)
    i += 1
  end
  over[0] + dyn_arr.len
end

def main -> Int64
  mut fixed = Array[Int64].with_capacity(3_u64)
  fixed.push!(10)
  fixed.push!(20)
  fixed.push!(30)
  bump_elem!(mut fixed)
  lit = [1, 2, 3, 4]
  s1 = sum_arr(fixed) + sum_arr(lit)
  s2 = fannkuch_like(10)
  esc = escaping_arr()
  s3 = unbounded_push(3) + unbounded_push(7)
  s1 + s2 + esc.len + s3
end
"#;
        let checked = demantoid_typeck::check_str(src).expect("typecheck wave7 opt ok");
        let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        let (_, an, _) = optimize_program(&checked, &cfg);

        // Positive: straight-line with_capacity, array literal, and counted while with const param
        let main_info = &an.fn_info["main"];
        assert_eq!(main_info.stack_promoted_arrays.get("fixed"), Some(&3));
        assert_eq!(main_info.stack_promoted_arrays.get("lit"), Some(&4));
        let fann_info = &an.fn_info["fannkuch_like"];
        assert_eq!(fann_info.stack_promoted_arrays.get("perm"), Some(&10));

        // Negative: escaping array and unbounded/over-pushed arrays MUST NOT be promoted!
        assert!(
            !an.fn_info["escaping_arr"]
                .stack_promoted_arrays
                .contains_key("out"),
            "escaping array must NOT be stack-promoted"
        );
        assert!(
            !an.fn_info["unbounded_push"]
                .stack_promoted_arrays
                .contains_key("over"),
            "array with pushes > capacity must NOT be stack-promoted"
        );
        assert!(
            !an.fn_info["unbounded_push"]
                .stack_promoted_arrays
                .contains_key("dyn_arr"),
            "array pushed inside non-constant loop must NOT be stack-promoted"
        );

        // Struct field bounds from refined field type & struct invariant
        let rate_b = an
            .struct_field_bounds
            .get(&("BoundedBox".to_string(), "rate".to_string()))
            .expect("BoundedBox.rate bound");
        assert_eq!(rate_b.to_llvm_range(), Some((64, 0, 10001)));
        let count_b = an
            .struct_field_bounds
            .get(&("BoundedBox".to_string(), "count".to_string()))
            .expect("BoundedBox.count bound");
        assert_eq!(count_b.to_llvm_range(), Some((64, 0, 256)));
    }
}
