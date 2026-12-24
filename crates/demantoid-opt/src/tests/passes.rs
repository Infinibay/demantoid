use super::*;
use demantoid_typeck::check_str;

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
