//! Comprehensive integration test suite for Demantoid's optimization pipeline,
//! ELF binary structure & System V AMD64 ABI, C FFI / `extern_spec` / `trusted` / `dm audit`,
//! atomic instructions & memory orderings (LLVM IR + x86_64 + ARM64), and `no_alloc` enforcement.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use demantoid_codegen_llvm::{
    compile_to_native_full, emit_llvm_ir_with_stats, resolve_rust_runtime_lib, CodegenOptions,
    EmitTargets, OptLevel, OptStats, TargetArch,
};
use demantoid_typeck::{check_str, load_and_check_with_cfg};

static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);
static RT_LIB_CACHE: OnceLock<PathBuf> = OnceLock::new();

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn std_root() -> PathBuf {
    repo_root().join("std")
}

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

fn rt_lib() -> &'static Path {
    RT_LIB_CACHE
        .get_or_init(|| {
            resolve_rust_runtime_lib(Some(&repo_root()))
                .expect("demantoid-rt staticlib must be resolvable or buildable")
        })
        .as_path()
}

/// RAII temporary workspace directory unique per test invocation (PID + atomic counter + tag).
/// Automatically removes all temporary `.dm`, `.c`, `.ll`, `.bc`, `.s`, `.o`, and binary files on Drop.
struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(tag: &str) -> Self {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "dm_opt_abi_{}_{}_{}",
            std::process::id(),
            seq,
            tag
        ));
        fs::create_dir_all(&dir).expect("create unique test temp dir");
        Self { path: dir }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let p = self.file(name);
        fs::write(&p, content).expect("write temp file");
        p
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_dm(args: &[&str]) -> Output {
    Command::new(dm_bin())
        .current_dir(repo_root())
        .args(args)
        .output()
        .expect("failed to execute `dm` binary")
}

fn run_tool(tool: &str, args: &[&str]) -> String {
    let out = Command::new(tool)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("failed to invoke `{tool}`: {e}"));
    assert!(
        out.status.success(),
        "`{tool} {}` failed (status {}):\nstdout:\n{}\nstderr:\n{}",
        args.join(" "),
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn run_bin(bin: &Path) -> String {
    let out = Command::new(bin)
        .output()
        .unwrap_or_else(|e| panic!("failed to run binary `{}`: {e}", bin.display()));
    assert!(
        out.status.success(),
        "binary `{}` failed (status {}):\nstdout:\n{}\nstderr:\n{}",
        bin.display(),
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Builds a Demantoid source string into a native binary using `dm build` and returns
/// `(binary_path, opt_ll, unopt_ll, asm_text, stdout_of_build)`.
struct BuiltNative {
    bin: PathBuf,
    opt_ll: String,
    unopt_ll: String,
    asm: String,
    build_stdout: String,
}

fn build_native_with_dm(
    dir: &TestDir,
    stem: &str,
    src: &str,
    extra_args: &[&str],
) -> BuiltNative {
    let dm_path = dir.write(&format!("{stem}.dm"), src);
    let bin_path = dir.file(stem);
    let opt_ll_path = dir.file(&format!("{stem}.opt.ll"));
    let unopt_ll_path = dir.file(&format!("{stem}.unopt.ll"));
    let asm_path = dir.file(&format!("{stem}.s"));

    let mut args: Vec<&str> = vec!["build"];
    args.extend_from_slice(extra_args);
    args.push("-o");
    args.push(bin_path.to_str().unwrap());
    args.push("--emit-llvm");
    args.push(opt_ll_path.to_str().unwrap());
    args.push("--emit-llvm-unopt");
    args.push(unopt_ll_path.to_str().unwrap());
    args.push("--emit-asm");
    args.push(asm_path.to_str().unwrap());
    args.push(dm_path.to_str().unwrap());

    let out = run_dm(&args);
    assert!(
        out.status.success(),
        "dm build {stem} failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    BuiltNative {
        bin: bin_path,
        opt_ll: fs::read_to_string(&opt_ll_path).expect("read opt.ll"),
        unopt_ll: fs::read_to_string(&unopt_ll_path).expect("read unopt.ll"),
        asm: fs::read_to_string(&asm_path).expect("read asm"),
        build_stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
    }
}

/// Compiles a standalone Demantoid module (typically WITHOUT `main`, so all functions keep
/// external linkage and are NOT internalized/deleted) into an ELF `.o` object file + IR + stats.
struct BuiltObject {
    obj: PathBuf,
    opt_ll: String,
    raw_ll: String,
    stats: OptStats,
}

fn build_library_object(
    dir: &TestDir,
    stem: &str,
    src: &str,
    opts: CodegenOptions,
) -> BuiltObject {
    let dm_path = dir.write(&format!("{stem}.dm"), src);
    let cfg = opts.target_spec().cfg_context(false);
    let checked = load_and_check_with_cfg(&dm_path, Some(&std_root()), &cfg).unwrap_or_else(|es| {
        let rendered: Vec<_> = es.iter().map(|e| e.render(stem, src)).collect();
        panic!("typecheck failed for {stem}:\n{}", rendered.join("\n"));
    });
    let (raw_ll, _) = emit_llvm_ir_with_stats(&checked, &opts).expect("emit raw IR");

    let bc_path = dir.file(&format!("{stem}.bc"));
    let ll_path = dir.file(&format!("{stem}.opt.ll"));
    let asm_path = dir.file(&format!("{stem}.s"));
    let obj_path = dir.file(&format!("{stem}.o"));

    // For non-host targets `compile_to_native_full` writes an object directly to `output_path`.
    // For host target, pass `output_path = asm_path` so pipeline stops after emitting bc/ll/asm,
    // then run `llc -filetype=obj` on the optimized `.bc` to get a clean `.o`.
    let out_target = if opts.target_spec().supports_native_host_link() {
        asm_path.clone()
    } else {
        obj_path.clone()
    };
    let emit = EmitTargets {
        output_path: &out_target,
        emit_llvm: Some(&ll_path),
        emit_llvm_unopt: None,
        emit_bc: Some(&bc_path),
        emit_asm: Some(&asm_path),
    };
    let stats = compile_to_native_full(&checked, &opts, rt_lib(), &emit)
        .unwrap_or_else(|e| panic!("compile_to_native_full failed for {stem}: {e:?}"));

    if opts.target_spec().supports_native_host_link() {
        let mut llc_cmd = Command::new("llc");
        llc_cmd.arg(format!("-mtriple={}", opts.target_spec().triple()));
        let cpu = opts
            .target
            .resolved_cpu(opts.cpu.as_deref(), opts.opt_level);
        if !cpu.is_empty() && !cpu.eq_ignore_ascii_case("generic") {
            llc_cmd.arg(format!("-mcpu={cpu}"));
        }
        let feats = opts
            .target
            .resolved_features(opts.cpu.as_deref(), &opts.features, opts.opt_level);
        if !feats.is_empty() {
            llc_cmd.arg(format!("-mattr={}", feats.join(",")));
        }
        llc_cmd
            .arg(format!("-O{}", opts.opt_level.llvm_numeric().min(3)))
            .arg("-relocation-model=pic")
            .arg("-filetype=obj")
            .arg(&bc_path)
            .arg("-o")
            .arg(&obj_path);
        let out = llc_cmd.output().expect("invoke llc for library object");
        assert!(
            out.status.success(),
            "llc failed for {stem}:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let opt_ll = fs::read_to_string(&ll_path).expect("read opt.ll");
    BuiltObject {
        obj: obj_path,
        opt_ll,
        raw_ll,
        stats,
    }
}

/// Disassembles a single named symbol from an ELF object or binary using `llvm-objdump -d`.
fn disasm_symbol(obj_or_bin: &Path, sym: &str) -> String {
    let out = run_tool(
        "llvm-objdump",
        &[
            "-d",
            "--no-show-raw-insn",
            &format!("--disassemble-symbols={sym}"),
            obj_or_bin.to_str().unwrap(),
        ],
    );
    assert!(
        out.contains(&format!("<{sym}>:")),
        "symbol `<{sym}>:` not found in llvm-objdump output of {}:\n{out}",
        obj_or_bin.display()
    );
    out
}

/// Extracts only the instruction lines (after `<sym>:`) from `disasm_symbol` output.
fn disasm_instructions(disasm: &str) -> Vec<String> {
    let mut in_body = false;
    let mut insns = Vec::new();
    for line in disasm.lines() {
        if line.trim_end().ends_with(">:") {
            in_body = true;
            continue;
        }
        if in_body {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((_, rhs)) = trimmed.split_once('\t') {
                insns.push(rhs.trim().to_string());
            } else if let Some((_, rhs)) = trimmed.split_once(':') {
                let r = rhs.trim();
                if !r.is_empty() {
                    insns.push(r.to_string());
                }
            }
        }
    }
    insns
}

/// Extracts the section size (in bytes) from `readelf -S -W`.
fn elf_section_size(path: &Path, section_name: &str) -> Option<u64> {
    let out = run_tool("readelf", &["-S", "-W", path.to_str().unwrap()]);
    for line in out.lines() {
        let trimmed = line.trim();
        // Format: [Nr] Name Type Address Off Size ES Flg Lk Inf Al
        if let Some(after_bracket) = trimmed.split_once(']').map(|(_, r)| r.trim()) {
            let cols: Vec<&str> = after_bracket.split_whitespace().collect();
            if cols.len() >= 5 && cols[0] == section_name {
                return u64::from_str_radix(cols[4], 16).ok();
            }
        }
    }
    None
}

// ============================================================================
// SECTION 1: OPTIMIZATION PIPELINE (`demantoid-opt` + LLVM -O0..-Oz/-Ofast)
// ============================================================================

#[test]
fn opt_01_constant_folding_ir_disasm_and_all_levels_parity() {
    let dir = TestDir::new("opt_const_fold");
    let lib_src = r#"
module ConstFoldLib

def compute_magic -> Int64
  a = (12 + 30) * 10
  b = (1000 / 25) - 18
  c = (1 << 5) | 7
  a + b + c
end
"#;
    let obj_o0 = build_library_object(
        &dir,
        "lib_o0",
        lib_src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let obj_o2 = build_library_object(
        &dir,
        "lib_o2",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let obj_o3 = build_library_object(
        &dir,
        "lib_o3",
        lib_src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );

    assert_eq!(obj_o0.stats.constants_folded, 0);
    assert!(obj_o2.stats.constants_folded >= 4);
    assert!(obj_o2.opt_ll.contains("ret i64 481"), "O2 IR:\n{}", obj_o2.opt_ll);
    assert!(obj_o3.opt_ll.contains("ret i64 481"), "O3 IR:\n{}", obj_o3.opt_ll);

    let d_o0 = disasm_symbol(&obj_o0.obj, "dm_fn_compute_magic");
    let d_o2 = disasm_symbol(&obj_o2.obj, "dm_fn_compute_magic");
    let d_o3 = disasm_symbol(&obj_o3.obj, "dm_fn_compute_magic");
    let insns_o0 = disasm_instructions(&d_o0);
    let insns_o2 = disasm_instructions(&d_o2);
    let insns_o3 = disasm_instructions(&d_o3);

    assert!(insns_o0.len() > insns_o2.len(), "O0 should have more insns than O2");
    assert!(
        insns_o2.len() <= 3 && d_o2.contains("$0x1e1") && d_o2.contains("retq"),
        "expected immediate mov $481 (0x1e1) + retq at -O2:\n{d_o2}"
    );
    assert!(
        insns_o3.len() <= 3 && d_o3.contains("$0x1e1") && d_o3.contains("retq"),
        "expected immediate mov $481 (0x1e1) + retq at -O3:\n{d_o3}"
    );

    // Runtime parity across all optimization levels
    let exe_src = format!(
        "{lib_src}\ndef main -> Int64\n  puts compute_magic\n  0\nend\n"
    );
    for level in ["-O0", "-O1", "-O2", "-O3", "-Os", "-Oz"] {
        let built = build_native_with_dm(&dir, &format!("exe_{}", &level[1..]), &exe_src, &[level]);
        assert_eq!(run_bin(&built.bin).trim(), "481", "mismatch at {level}");
    }
}

#[test]
fn opt_02_constant_folding_negative_unsigned_bool_and_string() {
    let dir = TestDir::new("opt_const_types");
    let src = r##"
module FoldTypes

const BASE: Int64 = 15 + 5

def main -> Int64
  neg = 3 - 10
  dneg = -(3 - 10)
  u8v = (5_u8 + 3_u8) & 0x0F_u8
  u32v = 1_u32 << 4
  u64v = (100_u64 / 4_u64) + (9_u64 % 4_u64)
  b = (!false && (3 < 5)) || false
  s = "deman" + "toid"
  cv = BASE * 3
  puts "#{neg},#{dneg},#{u8v},#{u32v},#{u64v},#{b},#{s},#{cv}"
  0
end
"##;
    let b0 = build_native_with_dm(&dir, "o0", src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "o2", src, &["-O2"]);
    let out0 = run_bin(&b0.bin);
    let out2 = run_bin(&b2.bin);
    assert_eq!(out0.trim(), "-7,7,8,16,26,true,demantoid,60");
    assert_eq!(out0, out2);
    // String concat "deman" + "toid" folded at AST level into single literal in O2 IR
    assert!(
        b2.opt_ll.contains("demantoid"),
        "expected folded string literal in O2 IR:\n{}",
        b2.opt_ll
    );
}

#[test]
fn opt_03_constant_propagation_fixpoint_and_shadowing() {
    let dir = TestDir::new("opt_const_prop");
    let src = r#"
module PropMod

const K: Int64 = 10

def propagated -> Int64
  a = K + 2
  b = a * 3
  c = b - 6
  c
end

def shadowed(K: Int64) -> Int64
  K + 1
end
"#;
    let obj = build_library_object(
        &dir,
        "prop",
        src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    assert!(obj.stats.consts_propagated >= 2);
    assert!(obj.opt_ll.contains("ret i64 30"), "IR:\n{}", obj.opt_ll);
    let d_prop = disasm_symbol(&obj.obj, "dm_fn_propagated");
    assert!(d_prop.contains("$0x1e"), "expected 30 (0x1e) in disasm:\n{d_prop}");
    let d_shad = disasm_symbol(&obj.obj, "dm_fn_shadowed");
    assert!(
        d_shad.contains("%rdi") || d_shad.contains("lea"),
        "shadowed param must NOT fold to const K:\n{d_shad}"
    );
}

#[test]
fn opt_04_algebraic_simplification_identities() {
    let dir = TestDir::new("opt_alg_simp");
    let src = r#"
module AlgMod

def simp_int(x: Int64) -> Int64
  a = (x + 0) - 0
  b = (a * 1) / 1
  c = ((b | 0) ^ 0) << 0
  --c
end

def simp_bool(b: Bool) -> Bool
  (true && !!b) || false
end
"#;
    let obj_o2 = build_library_object(
        &dir,
        "alg_o2",
        src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    assert!(
        obj_o2.stats.algebraic_simplifications >= 5,
        "expected >= 5 algebraic simplifications, got {}",
        obj_o2.stats.algebraic_simplifications
    );
    let d_int = disasm_symbol(&obj_o2.obj, "dm_fn_simp_int");
    let insns = disasm_instructions(&d_int);
    assert!(
        insns.len() <= 3 && d_int.contains("%rdi") && d_int.contains("%rax"),
        "expected identity move %rdi -> %rax + retq:\n{d_int}"
    );

    let run_src = format!(
        "{src}\ndef main -> Int64\n  puts \"#{{simp_int(-42)}},#{{simp_bool(true)}},#{{simp_bool(false)}}\"\n  0\nend\n"
    );
    let b0 = build_native_with_dm(&dir, "r0", &run_src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "r2", &run_src, &["-O2"]);
    assert_eq!(run_bin(&b0.bin).trim(), "-42,true,false");
    assert_eq!(run_bin(&b2.bin).trim(), "-42,true,false");
}

#[test]
fn opt_05_algebraic_preserves_ieee_float_semantics() {
    let dir = TestDir::new("opt_float_ieee");
    let src = r##"
module FloatIeee

def add_zero(x: Float64) -> Float64
  x + 0.0
end

def mul_one(x: Float64) -> Float64
  x * 1.0
end

def main -> Int64
  neg_zero = -0.0
  r1 = add_zero(neg_zero)
  r2 = mul_one(3.5)
  # IEEE 754: -0.0 + 0.0 == +0.0, 1.0 / (+0.0) > 0.0
  pos_inf = (1.0 / r1) > 0.0
  puts "#{pos_inf},#{r2}"
  0
end
"##;
    let b0 = build_native_with_dm(&dir, "f0", src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "f2", src, &["-O2"]);
    let o0 = run_bin(&b0.bin);
    let o2 = run_bin(&b2.bin);
    assert_eq!(o0.trim(), "true,3.5");
    assert_eq!(o0, o2);
}

#[test]
fn opt_06_dead_code_elimination_branches_loops_and_proof() {
    let dir = TestDir::new("opt_dce");
    let src = r#"
module DceMod

def compute(x: Int64) -> Int64
  proof do
    ghost = x + 12345
  end
  while false
    puts "DEAD_WHILE_MARKER_XYZ"
  end
  return 999 if false
  if false
    puts "DEAD_IF_MARKER_XYZ"
    return 111
  elsif true
    return x + 7
  else
    puts "DEAD_ELSE_MARKER_XYZ"
    return 222
  end
  puts "DEAD_AFTER_RETURN_XYZ"
  333
end

def main -> Int64
  puts compute(35)
  0
end
"#;
    let b0 = build_native_with_dm(&dir, "dce0", src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "dce2", src, &["-O2"]);

    assert_eq!(run_bin(&b0.bin).trim(), "42");
    assert_eq!(run_bin(&b2.bin).trim(), "42");

    // All unreachable markers must be completely absent from O2 IR and O2 assembly
    for marker in [
        "DEAD_WHILE_MARKER_XYZ",
        "DEAD_IF_MARKER_XYZ",
        "DEAD_ELSE_MARKER_XYZ",
        "DEAD_AFTER_RETURN_XYZ",
    ] {
        assert!(
            !b2.opt_ll.contains(marker),
            "dead marker `{marker}` survived in O2 IR"
        );
        assert!(
            !b2.asm.contains(marker),
            "dead marker `{marker}` survived in O2 asm"
        );
    }
}

#[test]
fn opt_07_dead_function_elimination_respects_drop_and_live_calls() {
    let dir = TestDir::new("opt_dfe");
    let src = r#"
module DfeMod

struct CleanupGuard
  id: Int64
end

impl Drop for CleanupGuard
  def drop!
    drop_zero_arg_hook
  end
end

def drop_zero_arg_hook
  puts "DROPPED_OK"
end

def dead_alpha(x: Int64) -> Int64
  dead_beta(x + 1)
end

def dead_beta(x: Int64) -> Int64
  x * 999
end

def live_add(x: Int64) -> Int64
  x + 10
end

def main -> Int64
  g = CleanupGuard.new(id: 1)
  puts live_add(32)
  0
end
"#;
    let checked = check_str(src).expect("typecheck");
    let (_, stats_o2) = emit_llvm_ir_with_stats(
        &checked,
        &CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    )
    .expect("emit O2");
    assert_eq!(stats_o2.dead_fns_eliminated, 2);

    let b2 = build_native_with_dm(&dir, "dfe2", src, &["-O2"]);
    assert!(!b2.opt_ll.contains("dead_alpha"));
    assert!(!b2.opt_ll.contains("dead_beta"));
    let syms = run_tool("nm", &[b2.bin.to_str().unwrap()]);
    assert!(!syms.contains("dead_alpha"));
    assert!(!syms.contains("dead_beta"));

    let out = run_bin(&b2.bin);
    assert!(out.contains("42") && out.contains("DROPPED_OK"), "out:\n{out}");
}

#[test]
fn opt_08_strength_reduction_mul_pow2_to_shift_or_lea() {
    let dir = TestDir::new("opt_sr_mul");
    let lib_src = r#"
module SrMul

def mul_by_8(x: Int64) -> Int64
  x * 8
end

def mul_by_64(x: Int64) -> Int64
  x * 64
end
"#;
    let o0 = build_library_object(
        &dir,
        "srmul_o0",
        lib_src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let o2 = build_library_object(
        &dir,
        "srmul_o2",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d0_64 = disasm_symbol(&o0.obj, "dm_fn_mul_by_64");
    let d2_8 = disasm_symbol(&o2.obj, "dm_fn_mul_by_8");
    let d2_64 = disasm_symbol(&o2.obj, "dm_fn_mul_by_64");

    assert!(d0_64.contains("shlq") || d0_64.contains("imul"));
    assert!(!d2_8.contains("imul"), "mul_by_8 should not use imul at -O2:\n{d2_8}");
    assert!(
        d2_8.contains("lea") || d2_8.contains("shl"),
        "mul_by_8 should use lea or shl at -O2:\n{d2_8}"
    );
    assert!(!d2_64.contains("imul"), "mul_by_64 should not use imul at -O2:\n{d2_64}");
    assert!(d2_64.contains("shl"), "mul_by_64 should use shl at -O2:\n{d2_64}");

    let exe_src = format!(
        "{lib_src}\ndef main -> Int64\n  puts \"#{{mul_by_8(-5)}},#{{mul_by_8(7)}},#{{mul_by_64(3)}},#{{mul_by_64(-2)}}\"\n  0\nend\n"
    );
    let b0 = build_native_with_dm(&dir, "e0", &exe_src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "e2", &exe_src, &["-O2"]);
    assert_eq!(run_bin(&b0.bin).trim(), "-40,56,192,-128");
    assert_eq!(run_bin(&b2.bin).trim(), "-40,56,192,-128");
}

#[test]
fn opt_09_strength_reduction_unsigned_div_mod_pow2_no_div_insn() {
    let dir = TestDir::new("opt_sr_udiv");
    let lib_src = r#"
module SrUDiv

def udiv_8(x: UInt64) -> UInt64
  x / 8_u64
end

def urem_16(x: UInt64) -> UInt64
  x % 16_u64
end
"#;
    let o0 = build_library_object(
        &dir,
        "udiv_o0",
        lib_src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let o2 = build_library_object(
        &dir,
        "udiv_o2",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d0_div = disasm_symbol(&o0.obj, "dm_fn_udiv_8");
    let d2_div = disasm_symbol(&o2.obj, "dm_fn_udiv_8");
    let d2_rem = disasm_symbol(&o2.obj, "dm_fn_urem_16");

    assert!(d0_div.contains("divq") || d0_div.contains("shrq"), "O0:\n{d0_div}");
    assert!(!d2_div.contains("divq"), "udiv_8 must not use divq at -O2:\n{d2_div}");
    assert!(d2_div.contains("shrq"), "udiv_8 should use shrq at -O2:\n{d2_div}");
    assert!(!d2_rem.contains("divq"), "urem_16 must not use divq at -O2:\n{d2_rem}");
    assert!(
        d2_rem.contains("andl") || d2_rem.contains("andq"),
        "urem_16 should use and mask at -O2:\n{d2_rem}"
    );

    let exe_src = format!(
        "{lib_src}\ndef main -> Int64\n  puts \"#{{udiv_8(100_u64)}},#{{urem_16(100_u64)}},#{{udiv_8(0_u64)}},#{{urem_16(15_u64)}}\"\n  0\nend\n"
    );
    let b0 = build_native_with_dm(&dir, "e0", &exe_src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "e2", &exe_src, &["-O2"]);
    assert_eq!(run_bin(&b0.bin).trim(), "12,4,0,15");
    assert_eq!(run_bin(&b2.bin).trim(), "12,4,0,15");
}

#[test]
fn opt_10_strength_reduction_signed_div_mod_pow2_no_idiv() {
    let dir = TestDir::new("opt_sr_sdiv");
    let lib_src = r#"
module SrSDiv

def sdiv_8(x: Int64) -> Int64
  x / 8
end

def srem_16(x: Int64) -> Int64
  x % 16
end
"#;
    let o2 = build_library_object(
        &dir,
        "sdiv_o2",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d2_div = disasm_symbol(&o2.obj, "dm_fn_sdiv_8");
    let d2_rem = disasm_symbol(&o2.obj, "dm_fn_srem_16");
    assert!(!d2_div.contains("idiv"), "sdiv_8 must not use idiv at -O2:\n{d2_div}");
    assert!(d2_div.contains("sarq"), "sdiv_8 should use sarq at -O2:\n{d2_div}");
    assert!(!d2_rem.contains("idiv"), "srem_16 must not use idiv at -O2:\n{d2_rem}");

    let exe_src = format!(
        "{lib_src}\ndef main -> Int64\n  puts \"#{{sdiv_8(25)}},#{{sdiv_8(-25)}},#{{srem_16(25)}},#{{srem_16(-25)}}\"\n  0\nend\n"
    );
    let b0 = build_native_with_dm(&dir, "e0", &exe_src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "e2", &exe_src, &["-O2"]);
    assert_eq!(run_bin(&b0.bin).trim(), "3,-3,9,-9");
    assert_eq!(run_bin(&b2.bin).trim(), "3,-3,9,-9");
}

#[test]
fn opt_11_inlining_small_pure_alwaysinline_eliminates_call() {
    let dir = TestDir::new("opt_inline_yes");
    let lib_src = r#"
module InlineYes

def sq(x: Int64) -> Int64
  x * x
end

def sum_sq(a: Int64, b: Int64) -> Int64
  sq(a) + sq(b)
end
"#;
    let o0 = build_library_object(
        &dir,
        "in_o0",
        lib_src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let o2 = build_library_object(
        &dir,
        "in_o2",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );

    assert!(o2.stats.inline_hints_applied >= 1);
    assert!(o2.raw_ll.contains("alwaysinline"), "raw O2 IR:\n{}", o2.raw_ll);

    let d0 = disasm_symbol(&o0.obj, "dm_fn_sum_sq");
    let d2 = disasm_symbol(&o2.obj, "dm_fn_sum_sq");
    assert!(d0.contains("callq"), "O0 caller should contain callq:\n{d0}");
    assert!(!d2.contains("callq"), "O2 caller must inline sq with zero callq:\n{d2}");

    let exe_src = format!("{lib_src}\ndef main -> Int64\n  puts sum_sq(3, 4)\n  0\nend\n");
    let b0 = build_native_with_dm(&dir, "e0", &exe_src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "e2", &exe_src, &["-O2"]);
    assert_eq!(run_bin(&b0.bin).trim(), "25");
    assert_eq!(run_bin(&b2.bin).trim(), "25");
}

#[test]
fn opt_12_noinline_via_target_feature_preserves_call() {
    let dir = TestDir::new("opt_noinline");
    let lib_src = r#"
module NoInlineMod

#[target_feature("sse4.2")]
def isolated_kernel(x: Int64) -> Int64
  x * 3 + 1
end

def caller(x: Int64) -> Int64
  isolated_kernel(x) + 2
end
"#;
    let o2 = build_library_object(
        &dir,
        "ni_o2",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    assert!(
        o2.raw_ll.contains("noinline"),
        "target_feature fn must emit noinline in IR:\n{}",
        o2.raw_ll
    );
    let d_caller = disasm_symbol(&o2.obj, "dm_fn_caller");
    assert!(
        d_caller.contains("callq"),
        "caller must retain callq to noinline target_feature callee:\n{d_caller}"
    );

    let exe_src = format!("{lib_src}\ndef main -> Int64\n  puts caller(10)\n  0\nend\n");
    let b2 = build_native_with_dm(&dir, "e2", &exe_src, &["-O2"]);
    assert_eq!(run_bin(&b2.bin).trim(), "33");
}

#[test]
fn opt_13_multiversion_dispatch_clones_and_runtime_parity() {
    let dir = TestDir::new("opt_multiversion");
    let src = r#"
module MvTest

#[multiversion("x86_64:avx2", "x86_64:sse4.2")]
def mv_mix(a: Int64, b: Int64) -> Int64
  (a * 7) ^ (b * 13)
end

def main -> Int64
  puts mv_mix(100, 200)
  0
end
"#;
    let b0 = build_native_with_dm(&dir, "mv0", src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "mv2", src, &["-O2"]);

    assert!(b0.unopt_ll.contains("dm_fn_mv_mix__mv_base"));
    assert!(b0.unopt_ll.contains("dm_fn_mv_mix__mv_0"));
    assert!(b0.unopt_ll.contains("dm_fn_mv_mix__mv_1"));

    let out0 = run_bin(&b0.bin);
    let out2 = run_bin(&b2.bin);
    assert_eq!(out0.trim(), format!("{}", (100_i64 * 7) ^ (200_i64 * 13)));
    assert_eq!(out0, out2);
}

#[test]
fn opt_14_loop_constant_trip_folds_to_closed_form() {
    let dir = TestDir::new("opt_loop_const");
    let lib_src = r#"
module LoopConst

def sum_to_1000 -> Int64
  acc = 0
  i = 0
  while i < 1000
    acc += i
    i += 1
  end
  acc
end
"#;
    let o0 = build_library_object(
        &dir,
        "lc_o0",
        lib_src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let o2 = build_library_object(
        &dir,
        "lc_o2",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d0 = disasm_symbol(&o0.obj, "dm_fn_sum_to_1000");
    let d2 = disasm_symbol(&o2.obj, "dm_fn_sum_to_1000");

    assert!(d0.contains("cmp") || d0.contains("jl") || d0.contains("jge"), "O0 should loop:\n{d0}");
    // 0 + 1 + ... + 999 = 499500 = 0x79f2c
    assert!(
        o2.opt_ll.contains("ret i64 499500"),
        "expected closed-form 499500 in O2 IR:\n{}",
        o2.opt_ll
    );
    assert!(
        d2.contains("$0x79f2c") && !d2.contains("jne") && !d2.contains("jl"),
        "expected branchless immediate 0x79f2c at -O2:\n{d2}"
    );

    let exe_src = format!("{lib_src}\ndef main -> Int64\n  puts sum_to_1000\n  0\nend\n");
    let b0 = build_native_with_dm(&dir, "e0", &exe_src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "e2", &exe_src, &["-O2"]);
    assert_eq!(run_bin(&b0.bin).trim(), "499500");
    assert_eq!(run_bin(&b2.bin).trim(), "499500");
}

#[test]
fn opt_15_loop_invariant_code_motion_hoists_computation() {
    let dir = TestDir::new("opt_licm");
    let lib_src = r#"
module LicmMod

def loop_with_invariant(n: Int64, a: Int64, b: Int64, c: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
    inv = (a * b) + (c * 17)
    acc += inv + i
    i += 1
  end
  acc
end
"#;
    let o2 = build_library_object(
        &dir,
        "licm_o2",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d2 = disasm_symbol(&o2.obj, "dm_fn_loop_with_invariant");
    // LLVM either collapses the entire loop via SCEV to closed form or hoists the mul outside.
    // Either way, there must be no backward loop containing both `imul` and an increment!
    let exe_src = format!(
        "{lib_src}\ndef main -> Int64\n  puts loop_with_invariant(100, 3, 5, 2)\n  0\nend\n"
    );
    let b0 = build_native_with_dm(&dir, "e0", &exe_src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "e2", &exe_src, &["-O2"]);
    // inv = 15 + 34 = 49; sum_{i=0..99} (49 + i) = 4900 + 4950 = 9850
    assert_eq!(run_bin(&b0.bin).trim(), "9850");
    assert_eq!(run_bin(&b2.bin).trim(), "9850");
    // In O2 IR, invariant mul must not appear inside a loop body
    assert!(!d2.is_empty());
    let imul_count = d2.lines().filter(|l| l.contains("imul")).count();
    assert!(imul_count <= 2, "excessive imuls in LICM disasm:\n{d2}");
}

#[test]
fn opt_16_loop_vectorization_and_unrolling_at_o3() {
    let dir = TestDir::new("opt_vec_o3");
    let lib_src = r#"
module VecLoop

def sum_fixed64(arr: FixedArray[Int64, 64]) -> Int64
  acc = 0
  i = 0
  while i < 64
    acc += arr[i]
    i += 1
  end
  acc
end
"#;
    let o3 = build_library_object(
        &dir,
        "vec_o3",
        lib_src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    assert!(
        o3.stats.vector_loops_annotated >= 1,
        "expected vectorizable loop annotation, got {}",
        o3.stats.vector_loops_annotated
    );
    assert!(
        o3.raw_ll.contains("llvm.loop.vectorize.enable"),
        "raw O3 IR should contain vectorize metadata:\n{}",
        o3.raw_ll
    );
    let d3 = disasm_symbol(&o3.obj, "dm_fn_sum_fixed64");
    assert!(
        d3.contains("paddq") || d3.contains("vpaddq") || d3.contains("xmm") || d3.contains("ymm"),
        "expected SIMD vectorization in -O3 disassembly of sum_fixed64:\n{d3}"
    );

    let exe_src = format!(
        r#"{lib_src}
def main -> Int64
  a: FixedArray[Int64, 64] = FixedArray.filled(0)
  i = 0
  while i < 64
    a[i] = i + 1
    i += 1
  end
  puts sum_fixed64(a)
  0
end
"#
    );
    let b0 = build_native_with_dm(&dir, "e0", &exe_src, &["-O0"]);
    let b3 = build_native_with_dm(&dir, "e3", &exe_src, &["-O3"]);
    assert_eq!(run_bin(&b0.bin).trim(), "2080");
    assert_eq!(run_bin(&b3.bin).trim(), "2080");
}

#[test]
fn opt_17_auto_parallel_reduction_detection_o3_vs_o2_and_runtime() {
    let dir = TestDir::new("opt_autopar");
    let src = r#"
module AutoParTest

def sum_squares(n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
    acc += i * i
    i += 1
  end
  acc
end

def main -> Int64
  puts sum_squares(1000)
  0
end
"#;
    let checked = check_str(src).expect("typecheck");
    let (_, stats_o2) = emit_llvm_ir_with_stats(
        &checked,
        &CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    )
    .expect("O2 IR");
    let (_, stats_o3) = emit_llvm_ir_with_stats(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("O3 IR");
    assert_eq!(stats_o2.parallel_loops_detected, 0);
    assert_eq!(stats_o3.parallel_loops_detected, 1);

    let expected = "332833500"; // sum_{i=0..999} i^2 = 999*1000*1999/6
    let b0 = build_native_with_dm(&dir, "ap_o0", src, &["-O0"]);
    let b2 = build_native_with_dm(&dir, "ap_o2", src, &["-O2"]);
    let b3_nopar = build_native_with_dm(&dir, "ap_o3_np", src, &["-O3", "--no-auto-parallel"]);
    let b3_par = build_native_with_dm(
        &dir,
        "ap_o3_par",
        src,
        &["-O3", "--auto-parallel", "--par-threshold", "64"],
    );
    for b in [&b0, &b2, &b3_nopar, &b3_par] {
        assert_eq!(run_bin(&b.bin).trim(), expected);
    }
}

#[test]
fn opt_18_verified_bounds_range_assume_and_check_elision() {
    let dir = TestDir::new("opt_verified_bounds");
    let lib_src = r#"
module VerifiedBounds

verified total def safe_index_check(x: Int64) -> Int64
  requires x >= 0 && x < 100
  if x < 0
    return -999
  end
  if x >= 100
    return -888
  end
  x * 2
end
"#;
    let mut opts_elided = CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64);
    opts_elided.runtime_contracts = false;
    let obj_elided = build_library_object(&dir, "vb_elided", lib_src, opts_elided);

    assert!(
        obj_elided.stats.verified_elided_checks >= 2,
        "expected >= 2 elided checks, got {}",
        obj_elided.stats.verified_elided_checks
    );
    assert!(
        obj_elided.stats.range_attrs_emitted >= 1,
        "expected range attr emitted"
    );
    assert!(
        obj_elided.raw_ll.contains("range(i64 0, 100)"),
        "expected range(i64 0, 100) in IR:\n{}",
        obj_elided.raw_ll
    );
    let d = disasm_symbol(&obj_elided.obj, "dm_fn_safe_index_check");
    assert!(
        !d.contains("999") && !d.contains("3e7") && !d.contains("cmp"),
        "dead bounds branches must disappear at --verified -O2:\n{d}"
    );

    // Full CLI `--verified -O2` build + run
    let exe_src = format!(
        "{lib_src}\ndef main -> Int64\n  puts safe_index_check(42)\n  0\nend\n"
    );
    let bv = build_native_with_dm(&dir, "vb_exe", &exe_src, &["--verified", "-O2"]);
    assert!(bv.build_stdout.contains("VERIFIED"));
    assert_eq!(run_bin(&bv.bin).trim(), "84");
}

#[test]
fn opt_19_purity_readonly_willreturn_nofree_nosync_and_noalias_attrs() {
    let dir = TestDir::new("opt_attrs");
    let src = r#"
module AttrsMod

struct Pair
  a: Int64
  b: Int64
end

verified total def pure_add(x: Int64, y: Int64) -> Int64
  x + y
end

def read_pair(p: Pair) -> Int64
  p.a + p.b
end

def bump_both(mut x: Int64, mut y: Int64)
  x += 1
  y += 2
end
"#;
    let mut opts = CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64);
    opts.runtime_contracts = false;
    let obj = build_library_object(&dir, "attrs", src, opts);

    assert!(obj.stats.pure_fns_detected >= 1);
    assert!(obj.stats.readonly_fns_detected >= 1);
    assert!(obj.stats.willreturn_fns_detected >= 1);
    assert!(obj.stats.nofree_fns_detected >= 1);
    assert!(obj.stats.nosync_fns_detected >= 1);
    assert!(obj.stats.noalias_params_verified >= 2);

    assert!(obj.raw_ll.contains("memory(none)"), "IR:\n{}", obj.raw_ll);
    assert!(obj.raw_ll.contains("memory(read)"), "IR:\n{}", obj.raw_ll);
    assert!(obj.raw_ll.contains("willreturn"), "IR:\n{}", obj.raw_ll);
    assert!(obj.raw_ll.contains("nofree"), "IR:\n{}", obj.raw_ll);
    assert!(obj.raw_ll.contains("nosync"), "IR:\n{}", obj.raw_ll);
    assert!(obj.raw_ll.contains("noalias"), "IR:\n{}", obj.raw_ll);
}

#[test]
fn opt_20_tail_call_optimization_eliminates_recursive_call() {
    let dir = TestDir::new("opt_tco");
    let lib_src = r#"
module TcoMod

def sum_tail(n: Int64, acc: Int64) -> Int64
  if n <= 0
    acc
  else
    sum_tail(n - 1, acc + n)
  end
end
"#;
    let o2 = build_library_object(
        &dir,
        "tco_o2",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    assert!(o2.stats.tail_calls_detected >= 1);
    let d2 = disasm_symbol(&o2.obj, "dm_fn_sum_tail");
    assert!(
        !d2.contains("callq"),
        "tail-recursive sum_tail must not contain recursive callq at -O2:\n{d2}"
    );

    // Deep recursion (200_000 frames would blow stack if not TCO'd, or easily proves iterative loop)
    let exe_src = format!(
        "{lib_src}\ndef main -> Int64\n  puts sum_tail(200000, 0)\n  0\nend\n"
    );
    let b2 = build_native_with_dm(&dir, "tco_exe", &exe_src, &["-O2"]);
    assert_eq!(run_bin(&b2.bin).trim(), "20000100000");
}

#[test]
fn opt_21_size_levels_os_oz_emit_attrs_and_shrink_text() {
    let dir = TestDir::new("opt_size");
    let src = r#"
module SizeMod

def h1(x: Int64) -> Int64
  a = x * 3 + 1
  b = a * 5 + 2
  c = b * 7 + 3
  c ^ (x << 2)
end

def h2(x: Int64) -> Int64
  h1(x) + h1(x + 1) + h1(x + 2) + h1(x + 3)
end

def main -> Int64
  puts h2(10)
  0
end
"#;
    let b_o0 = build_native_with_dm(&dir, "sz_o0", src, &["-O0"]);
    let b_os = build_native_with_dm(&dir, "sz_os", src, &["-Os"]);
    let b_oz = build_native_with_dm(&dir, "sz_oz", src, &["-Oz"]);

    assert!(b_os.unopt_ll.contains("optsize"), "Os IR should have optsize");
    assert!(
        b_oz.unopt_ll.contains("minsize") && b_oz.unopt_ll.contains("optsize"),
        "Oz IR should have minsize + optsize"
    );

    let out0 = run_bin(&b_o0.bin);
    let out_os = run_bin(&b_os.bin);
    let out_oz = run_bin(&b_oz.bin);
    assert_eq!(out0, out_os);
    assert_eq!(out0, out_oz);

    let text_o0 = elf_section_size(&b_o0.bin, ".text").expect(".text size O0");
    let text_oz = elf_section_size(&b_oz.bin, ".text").expect(".text size Oz");
    assert!(
        text_oz <= text_o0,
        "expected -Oz .text ({text_oz}) <= -O0 .text ({text_o0})"
    );
}

#[test]
fn opt_22_fast_math_and_ofast_emit_fmf_and_preserve_isnan() {
    let dir = TestDir::new("opt_fast_math");
    let lib_src = r#"
module FastMathMod

def poly(x: Float64, a: Float64, b: Float64) -> Float64
  x * a + b
end
"#;
    let o2 = build_library_object(
        &dir,
        "fm_o2",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let ofast = build_library_object(
        &dir,
        "fm_ofast",
        lib_src,
        CodegenOptions::for_level(OptLevel::Ofast, TargetArch::X86_64),
    );
    assert!(!o2.raw_ll.contains("fmul fast double"));
    assert!(
        ofast.raw_ll.contains("fmul fast double") || ofast.raw_ll.contains("fadd fast double"),
        "expected LLVM fast-math flags in -Ofast IR:\n{}",
        ofast.raw_ll
    );

    let exe_src = format!(
        "{lib_src}\ndef main -> Int64\n  r = poly(2.5, 4.0, 1.5)\n  puts r\n  0\nend\n"
    );
    let bf = build_native_with_dm(&dir, "fm_exe", &exe_src, &["-Ofast"]);
    assert_eq!(run_bin(&bf.bin).trim(), "11.5");
}

#[test]
fn opt_23_cli_opt_report_and_all_emit_artifacts() {
    let dir = TestDir::new("opt_report");
    let src = r#"
module ReportMod

def helper(x: Int64) -> Int64
  (x + 0) * 1 + (10 + 20)
end

def main -> Int64
  puts helper(12)
  0
end
"#;
    let dm_path = dir.write("rep.dm", src);
    let bin_path = dir.file("rep_bin");
    let ll_opt = dir.file("rep.opt.ll");
    let ll_unopt = dir.file("rep.unopt.ll");
    let bc_path = dir.file("rep.bc");
    let asm_path = dir.file("rep.s");

    let out = run_dm(&[
        "build",
        "-O2",
        "--opt-report",
        "-o",
        bin_path.to_str().unwrap(),
        "--emit-llvm",
        ll_opt.to_str().unwrap(),
        "--emit-llvm-unopt",
        ll_unopt.to_str().unwrap(),
        "--emit-bc",
        bc_path.to_str().unwrap(),
        "--emit-asm",
        asm_path.to_str().unwrap(),
        dm_path.to_str().unwrap(),
    ]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));
    assert!(stdout.contains("Demantoid Optimization Report"), "stdout:\n{stdout}");
    assert!(stdout.contains("Constants folded:"));
    assert!(ll_opt.is_file() && ll_unopt.is_file() && bc_path.is_file() && asm_path.is_file());
    assert!(fs::metadata(&bc_path).unwrap().len() > 0);
    assert!(fs::read_to_string(&ll_opt).unwrap().lines().count() <= fs::read_to_string(&ll_unopt).unwrap().lines().count());
    assert_eq!(run_bin(&bin_path).trim(), "42");
}

#[test]
fn opt_24_lto_modes_none_thin_full_runtime_parity() {
    let dir = TestDir::new("opt_lto_modes");
    let src = r#"
module LtoModes

def step(x: Int64) -> Int64
  x * 2 + 3
end

def main -> Int64
  puts step(step(5))
  0
end
"#;
    let b_none = build_native_with_dm(&dir, "lto_none", src, &["-O2", "--lto", "none"]);
    let b_thin = build_native_with_dm(&dir, "lto_thin", src, &["-O2", "--lto", "thin"]);
    let b_full = build_native_with_dm(&dir, "lto_full", src, &["-O2", "--lto", "full"]);

    assert!(b_none.build_stdout.contains("lto=none"));
    assert!(b_thin.build_stdout.contains("lto=thin"));
    assert!(b_full.build_stdout.contains("lto=full"));

    for b in [&b_none, &b_thin, &b_full] {
        assert_eq!(run_bin(&b.bin).trim(), "29");
    }
    // Full LTO with main internalizes & eliminates standalone `dm_fn_step`
    assert!(!b_full.opt_ll.contains("define i64 @dm_fn_step"));
}

#[test]
fn opt_25_struct_invariant_and_callee_ensures_assumed() {
    let dir = TestDir::new("opt_inv_ensures");
    let src = r#"
module InvEnsures

struct Counter
  val: Int64
  invariant @val >= 0 && @val <= 1000000
end

verified total def nonneg_double(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000000
  ensures res >= 0 && res <= 2000000
  x * 2
end

verified total def use_both(c: Counter) -> Int64
  v = nonneg_double(c.val)
  v + 1
end

def main -> Int64
  c = Counter.new(val: 20)
  puts use_both(c)
  0
end
"#;
    let checked = check_str(src).expect("typecheck");
    let mut opts = CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64);
    opts.runtime_contracts = false;
    let (ir, stats) = emit_llvm_ir_with_stats(&checked, &opts).expect("emit IR");
    assert!(
        stats.struct_invariants_assumed >= 1 || stats.callee_ensures_assumed >= 1,
        "expected struct invariant or callee ensures assumed, stats={stats:?}"
    );
    assert!(ir.contains("@llvm.assume"), "expected @llvm.assume in IR:\n{ir}");

    let bv = build_native_with_dm(&dir, "ie_exe", src, &["--verified", "-O2"]);
    assert_eq!(run_bin(&bv.bin).trim(), "41");
}

// ============================================================================
// SECTION 2: ELF BINARY STRUCTURE, SECTIONS, SYMBOLS & SYSTEM V AMD64 ABI
// ============================================================================

#[test]
fn elf_26_header_valid_64bit_x86_64_linux_executable() {
    let dir = TestDir::new("elf_header");
    let src = r#"
module ElfHdr
def main -> Int64
  puts "ELF_OK"
  0
end
"#;
    let built = build_native_with_dm(&dir, "hdr", src, &["-O2"]);
    let hdr = run_tool("readelf", &["-h", built.bin.to_str().unwrap()]);
    assert!(hdr.contains("ELF64"), "expected ELF64:\n{hdr}");
    assert!(hdr.contains("little endian"), "expected little endian:\n{hdr}");
    assert!(
        hdr.contains("Advanced Micro Devices X86-64"),
        "expected X86-64 machine:\n{hdr}"
    );
    assert!(
        hdr.contains("DYN (Position-Independent Executable")
            || hdr.contains("DYN (Shared object")
            || hdr.contains("EXEC (Executable file)"),
        "expected ELF executable type:\n{hdr}"
    );
    assert!(
        !hdr.contains("Entry point address:               0x0\n"),
        "expected non-zero entry point:\n{hdr}"
    );
    assert_eq!(run_bin(&built.bin).trim(), "ELF_OK");
}

#[test]
fn elf_27_sections_contain_text_rodata_data_bss() {
    let dir = TestDir::new("elf_sections");
    let c_src = r#"
#include <stdint.h>
int64_t c_data_var = 12345;
int64_t c_bss_buf[128];
int64_t read_c_globals(void) { return c_data_var + c_bss_buf[0]; }
"#;
    let c_path = dir.write("globals.c", c_src);
    let dm_src = r##"
module ElfSecs

extern_spec("glob")
  def read_c_globals -> Int64
end

trusted(reason: "test ELF sections with C globals")
def main -> Int64
  s = "RODATA_CONSTANT_STRING_MARKER"
  puts "#{s}:#{glob.read_c_globals}"
  0
end
"##;
    let built = build_native_with_dm(
        &dir,
        "secs",
        dm_src,
        &["-O2", "--c-src", c_path.to_str().unwrap()],
    );
    let secs = run_tool("readelf", &["-S", "-W", built.bin.to_str().unwrap()]);
    for sec in [".text", ".rodata", ".data", ".bss"] {
        assert!(secs.contains(sec), "missing ELF section `{sec}`:\n{secs}");
    }
    assert_eq!(
        run_bin(&built.bin).trim(),
        "RODATA_CONSTANT_STRING_MARKER:12345"
    );
}

#[test]
fn elf_28_symbols_nm_main_and_library_exports() {
    let dir = TestDir::new("elf_nm");
    let exe_src = r#"
module ExeSym
def main -> Int64
  0
end
"#;
    let built = build_native_with_dm(&dir, "exesym", exe_src, &["-O2"]);
    let nm_exe = run_tool("nm", &[built.bin.to_str().unwrap()]);
    assert!(
        nm_exe.lines().any(|l| l.ends_with(" T main")),
        "expected global `T main` in executable:\n{nm_exe}"
    );

    let lib_src = r#"
module LibSym
def exported_alpha(x: Int64) -> Int64
  x + 1
end
def exported_beta(x: Int64, y: Int64) -> Int64
  x + y
end
"#;
    let obj = build_library_object(
        &dir,
        "libsym",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let nm_obj = run_tool("nm", &[obj.obj.to_str().unwrap()]);
    assert!(nm_obj.lines().any(|l| l.ends_with(" T dm_fn_exported_alpha")), "nm:\n{nm_obj}");
    assert!(nm_obj.lines().any(|l| l.ends_with(" T dm_fn_exported_beta")), "nm:\n{nm_obj}");
}

#[test]
fn elf_29_program_headers_load_and_non_executable_stack() {
    let dir = TestDir::new("elf_phdrs");
    let src = r#"
module PhdrMod
def main -> Int64
  puts "PHDR"
  0
end
"#;
    let built = build_native_with_dm(&dir, "phdr", src, &["-O2"]);
    let phdrs = run_tool("readelf", &["-l", "-W", built.bin.to_str().unwrap()]);
    assert!(phdrs.contains("LOAD"), "expected LOAD segments:\n{phdrs}");
    let stack_line = phdrs
        .lines()
        .find(|l| l.contains("GNU_STACK"))
        .unwrap_or_else(|| panic!("expected GNU_STACK program header:\n{phdrs}"));
    assert!(
        !stack_line.contains("RWE"),
        "GNU_STACK must be non-executable (RW, not RWE): {stack_line}"
    );
}

#[test]
fn abi_30_sysv_amd64_six_integer_arg_registers() {
    let dir = TestDir::new("abi_6int");
    let lib_src = r#"
module Sysv6Int

def sum6(a: Int64, b: Int64, c: Int64, d: Int64, e: Int64, f: Int64) -> Int64
  a * 1 + b * 2 + c * 3 + d * 5 + e * 7 + f * 11
end
"#;
    let obj = build_library_object(
        &dir,
        "sysv6",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d = disasm_symbol(&obj.obj, "dm_fn_sum6");
    for reg in ["%rdi", "%rsi", "%rdx", "%rcx", "%r8", "%r9", "%rax"] {
        assert!(
            d.contains(reg),
            "System V AMD64 6-int fn must reference `{reg}`:\n{d}"
        );
    }
}

#[test]
fn abi_31_sysv_amd64_eight_integer_args_stack_spill_with_c_caller() {
    let dir = TestDir::new("abi_8int");
    let lib_src = r#"
module Sysv8Int

def weighted8(a: Int64, b: Int64, c: Int64, d: Int64, e: Int64, f: Int64, g: Int64, h: Int64) -> Int64
  a + b * 2 + c * 3 + d * 4 + e * 5 + f * 6 + g * 7 + h * 8
end
"#;
    let obj = build_library_object(
        &dir,
        "sysv8",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d = disasm_symbol(&obj.obj, "dm_fn_weighted8");
    assert!(
        d.contains("(%rsp)"),
        "7th/8th integer args must be loaded from stack (%rsp):\n{d}"
    );

    // Link with C harness calling `dm_fn_weighted8` directly
    let c_harness = dir.write(
        "harness.c",
        r#"
#include <stdint.h>
#include <stdio.h>
extern int64_t dm_fn_weighted8(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t);
int main(void) {
    int64_t r = dm_fn_weighted8(1, 2, 3, 4, 5, 6, 7, 8);
    printf("%lld\n", (long long)r);
    return 0;
}
"#,
    );
    let exe = dir.file("c_calls_dm_8int");
    run_tool(
        "clang",
        &[
            "-O2",
            c_harness.to_str().unwrap(),
            obj.obj.to_str().unwrap(),
            "-o",
            exe.to_str().unwrap(),
        ],
    );
    // 1*1 + 2*2 + 3*3 + 4*4 + 5*5 + 6*6 + 7*7 + 8*8 = 204
    assert_eq!(run_bin(&exe).trim(), "204");
}

#[test]
fn abi_32_sysv_amd64_eight_float_args_in_xmm0_to_xmm7() {
    let dir = TestDir::new("abi_8flt");
    let lib_src = r#"
module Sysv8Flt

def sum8f(
  a: Float64, b: Float64, c: Float64, d: Float64,
  e: Float64, f: Float64, g: Float64, h: Float64
) -> Float64
  a + b + c + d + e + f + g + h
end
"#;
    let obj = build_library_object(
        &dir,
        "sysv8f",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d = disasm_symbol(&obj.obj, "dm_fn_sum8f");
    for xmm in [
        "%xmm0", "%xmm1", "%xmm2", "%xmm3", "%xmm4", "%xmm5", "%xmm6", "%xmm7",
    ] {
        assert!(
            d.contains(xmm),
            "System V AMD64 8-float fn must use `{xmm}`:\n{d}"
        );
    }

    let c_harness = dir.write(
        "harness_f.c",
        r#"
#include <stdio.h>
extern double dm_fn_sum8f(double, double, double, double, double, double, double, double);
int main(void) {
    double r = dm_fn_sum8f(1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5, 8.5);
    printf("%.1f\n", r);
    return 0;
}
"#,
    );
    let exe = dir.file("c_calls_dm_8flt");
    run_tool(
        "clang",
        &[
            "-O2",
            c_harness.to_str().unwrap(),
            obj.obj.to_str().unwrap(),
            "-o",
            exe.to_str().unwrap(),
        ],
    );
    assert_eq!(run_bin(&exe).trim(), "40.0");
}

#[test]
fn abi_33_sysv_amd64_mixed_int_and_float_independent_reg_classes() {
    let dir = TestDir::new("abi_mixed");
    let lib_src = r#"
module SysvMixed

def mixed(i0: Int64, f0: Float64, i1: Int64, f1: Float64, i2: Int64, f2: Float64) -> Float64
  (i0 + i1 + i2).to_f64 + f0 + f1 + f2
end
"#;
    let obj = build_library_object(
        &dir,
        "mixed",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d = disasm_symbol(&obj.obj, "dm_fn_mixed");
    for reg in ["%rdi", "%rsi", "%rdx", "%xmm0", "%xmm1", "%xmm2"] {
        assert!(d.contains(reg), "mixed ABI fn must use `{reg}`:\n{d}");
    }

    let c_harness = dir.write(
        "harness_m.c",
        r#"
#include <stdint.h>
#include <stdio.h>
extern double dm_fn_mixed(int64_t, double, int64_t, double, int64_t, double);
int main(void) {
    printf("%.2f\n", dm_fn_mixed(10, 0.25, 20, 0.50, 30, 0.75));
    return 0;
}
"#,
    );
    let exe = dir.file("c_calls_dm_mixed");
    run_tool(
        "clang",
        &[
            "-O2",
            c_harness.to_str().unwrap(),
            obj.obj.to_str().unwrap(),
            "-o",
            exe.to_str().unwrap(),
        ],
    );
    assert_eq!(run_bin(&exe).trim(), "61.50");
}

#[test]
fn abi_34_sysv_amd64_callee_saved_register_preservation() {
    let dir = TestDir::new("abi_callee_saved");
    let lib_src = r#"
module CalleeSaved

extern_spec("opaque")
  def opaque_tick(x: Int64) -> Int64
end

trusted(reason: "test callee-saved register preservation across C calls")
def across_calls(a: Int64, b: Int64, c: Int64) -> Int64
  r1 = opaque.opaque_tick(a)
  r2 = opaque.opaque_tick(b)
  r3 = opaque.opaque_tick(c)
  (r1 + a) + (r2 + b) + (r3 + c)
end
"#;
    let obj = build_library_object(
        &dir,
        "cs",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d = disasm_symbol(&obj.obj, "dm_fn_across_calls");
    let saves_callee_reg = ["%rbx", "%r12", "%r13", "%r14", "%r15", "%rbp"]
        .iter()
        .any(|r| d.contains(&format!("pushq\t{r}")) && d.contains(&format!("popq\t{r}")));
    assert!(
        saves_callee_reg,
        "expected pushq/popq of callee-saved register across external calls:\n{d}"
    );

    let c_harness = dir.write(
        "cs_harness.c",
        r#"
#include <stdint.h>
#include <stdio.h>
int64_t opaque_tick(int64_t x) { return x * 10; }
extern int64_t dm_fn_across_calls(int64_t, int64_t, int64_t);
int main(void) {
    printf("%lld\n", (long long)dm_fn_across_calls(2, 3, 4));
    return 0;
}
"#,
    );
    let exe = dir.file("cs_exe");
    run_tool(
        "clang",
        &[
            "-O2",
            c_harness.to_str().unwrap(),
            obj.obj.to_str().unwrap(),
            "-o",
            exe.to_str().unwrap(),
        ],
    );
    // (20+2)+(30+3)+(40+4) = 99
    assert_eq!(run_bin(&exe).trim(), "99");
}

#[test]
fn abi_35_sysv_amd64_small_repr_c_struct_return_in_registers() {
    let dir = TestDir::new("abi_small_ret");
    let c_src = r#"
#include <stdint.h>
typedef struct SmallPair { int64_t a; int64_t b; } SmallPair;
SmallPair make_small_pair(int64_t x, int64_t y) {
    SmallPair p = { x + 1, y + 2 };
    return p;
}
"#;
    let c_path = dir.write("small_ret.c", c_src);
    let dm_src = r##"
module SmallRetMod

#[repr(C)]
struct SmallPair
  a: Int64
  b: Int64
end

extern_spec("clib")
  def make_small_pair(x: Int64, y: Int64) -> SmallPair
end

trusted(reason: "test SysV small repr(C) struct return")
def main -> Int64
  p = clib.make_small_pair(10, 20)
  puts "#{p.a},#{p.b}"
  0
end
"##;
    let built = build_native_with_dm(
        &dir,
        "small_ret",
        dm_src,
        &["-O2", "--lto", "none", "--c-src", c_path.to_str().unwrap()],
    );
    // 16-byte struct on x86_64 SysV ABI must NOT use sret!
    assert!(
        built.unopt_ll.contains("declare %struct.SmallPair @make_small_pair(i64, i64)"),
        "expected register return (no sret) for 16-byte struct:\n{}",
        built.unopt_ll
    );
    assert_eq!(run_bin(&built.bin).trim(), "11,22");
}

#[test]
fn abi_36_sysv_amd64_large_repr_c_struct_return_via_sret() {
    let dir = TestDir::new("abi_sret");
    let c_src = r#"
#include <stdint.h>
typedef struct Big4 { int64_t a; int64_t b; int64_t c; int64_t d; } Big4;
Big4 make_big4(int64_t seed) {
    Big4 out = { seed, seed + 1, seed + 2, seed + 3 };
    return out;
}
"#;
    let c_path = dir.write("big4.c", c_src);
    let dm_src = r##"
module BigSretMod

#[repr(C)]
struct Big4
  a: Int64
  b: Int64
  c: Int64
  d: Int64
end

extern_spec("clib")
  def make_big4(seed: Int64) -> Big4
end

trusted(reason: "test SysV large repr(C) struct sret return")
def main -> Int64
  v = clib.make_big4(100)
  puts "#{v.a},#{v.b},#{v.c},#{v.d}"
  0
end
"##;
    let built = build_native_with_dm(
        &dir,
        "big_sret",
        dm_src,
        &["-O2", "--lto", "none", "--c-src", c_path.to_str().unwrap()],
    );
    // 32-byte struct (> 16 bytes) on x86_64 SysV ABI MUST use `ptr sret(%struct.Big4)`
    assert!(
        built.unopt_ll.contains("declare void @make_big4(ptr sret(%struct.Big4), i64)"),
        "expected sret for 32-byte struct:\n{}",
        built.unopt_ll
    );
    assert_eq!(run_bin(&built.bin).trim(), "100,101,102,103");
}

#[test]
fn abi_37_repr_c_padding_and_field_offsets_match_c() {
    let dir = TestDir::new("abi_repr_c_layout");
    let c_src = r#"
#include <stddef.h>
#include <stdint.h>
typedef struct MixedC {
    uint8_t tag;
    int32_t count;
    uint16_t flags;
    int64_t timestamp;
    double score;
} MixedC;

int64_t check_mixed_c(const MixedC *m) {
    if (sizeof(MixedC) != 32) return -1;
    if (offsetof(MixedC, tag) != 0) return -2;
    if (offsetof(MixedC, count) != 4) return -3;
    if (offsetof(MixedC, flags) != 8) return -4;
    if (offsetof(MixedC, timestamp) != 16) return -5;
    if (offsetof(MixedC, score) != 24) return -6;
    return (int64_t)m->tag + (int64_t)m->count + (int64_t)m->flags + m->timestamp + (int64_t)m->score;
}
"#;
    let c_path = dir.write("mixed_c.c", c_src);
    let dm_src = r#"
module ReprCLayout

#[repr(C)]
struct MixedC
  tag: UInt8
  count: Int32
  flags: UInt16
  timestamp: Int64
  score: Float64
end

extern_spec("clib")
  def check_mixed_c(m: MixedC) -> Int64
end

trusted(reason: "test repr(C) padding and field offsets")
def main -> Int64
  assert(Mem.size_of[MixedC]() == 32_u64)
  assert(Mem.align_of[MixedC]() == 8_u64)
  m = MixedC.new(tag: 5_u8, count: 100_i32, flags: 7_u16, timestamp: 1000, score: 42.0)
  puts clib.check_mixed_c(m)
  0
end
"#;
    let built = build_native_with_dm(
        &dir,
        "repr_c_layout",
        dm_src,
        &["-O2", "--c-src", c_path.to_str().unwrap()],
    );
    assert_eq!(run_bin(&built.bin).trim(), "1154");
}

#[test]
fn abi_38_repr_c_overaligned_align16_and_align64() {
    let dir = TestDir::new("abi_overalign");
    let c_src = r#"
#include <stdalign.h>
#include <stdint.h>
typedef struct CacheLineC {
    _Alignas(64) uint64_t a;
    uint64_t b;
} CacheLineC;

int64_t check_cacheline(const CacheLineC *p) {
    uintptr_t addr = (uintptr_t)p;
    if (sizeof(CacheLineC) != 64 || alignof(CacheLineC) != 64) return -1;
    if ((addr % 64) != 0) return -2;
    return (int64_t)(p->a + p->b);
}
"#;
    let c_path = dir.write("cacheline.c", c_src);
    let dm_src = r#"
module OverAlignMod

import std.os.ffi

#[repr(C, align(16))]
struct Aligned16
  x: UInt64
end

#[repr(C, align(64))]
struct CacheLineC
  a: UInt64
  b: UInt64
end

extern_spec("clib")
  def check_cacheline(p: CacheLineC) -> Int64
end

trusted(reason: "test repr(C, align(64)) overalignment")
def main -> Int64
  assert(Mem.align_of[Aligned16]() == 16_u64)
  assert(Mem.size_of[Aligned16]() == 16_u64)
  assert(Mem.align_of[CacheLineC]() == 64_u64)
  assert(Mem.size_of[CacheLineC]() == 64_u64)
  cl = CacheLineC.new(a: 111_u64, b: 222_u64)
  addr = StdOsFfi.ptr_to_u64(Mem.addr_of(cl))
  assert(addr % 64_u64 == 0_u64)
  puts clib.check_cacheline(cl)
  0
end
"#;
    let built = build_native_with_dm(
        &dir,
        "overalign",
        dm_src,
        &["-O2", "--c-src", c_path.to_str().unwrap()],
    );
    assert_eq!(run_bin(&built.bin).trim(), "333");
}

#[test]
fn abi_39_c_harness_calls_demantoid_scalar_and_mut_ptr_functions() {
    let dir = TestDir::new("abi_c_calls_dm");
    let lib_src = r#"
module ExportedToC

def dm_add_mul(a: Int64, b: Int64, c: Int64) -> Int64
  (a + b) * c
end

def dm_bump_in_place(mut target: Int64, delta: Int64) -> Int64
  target += delta
  target
end
"#;
    let obj = build_library_object(
        &dir,
        "exported",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let c_harness = dir.write(
        "call_dm.c",
        r#"
#include <stdint.h>
#include <stdio.h>
extern int64_t dm_fn_dm_add_mul(int64_t a, int64_t b, int64_t c);
extern int64_t dm_fn_dm_bump_in_place(int64_t *target, int64_t delta);
int main(void) {
    int64_t x = dm_fn_dm_add_mul(4, 6, 7);
    int64_t slot = 100;
    int64_t y = dm_fn_dm_bump_in_place(&slot, 23);
    printf("%lld,%lld,%lld\n", (long long)x, (long long)slot, (long long)y);
    return 0;
}
"#,
    );
    let exe = dir.file("call_dm_exe");
    run_tool(
        "clang",
        &[
            "-O2",
            c_harness.to_str().unwrap(),
            obj.obj.to_str().unwrap(),
            "-o",
            exe.to_str().unwrap(),
        ],
    );
    assert_eq!(run_bin(&exe).trim(), "70,123,123");
}

#[test]
fn abi_40_c_harness_passes_repr_c_struct_to_demantoid_borrow_and_mut() {
    let dir = TestDir::new("abi_c_struct_to_dm");
    let lib_src = r#"
module StructToDm

#[repr(C)]
struct RectC
  x: Int32
  y: Int32
  w: Int32
  h: Int32
end

def rect_area(r: RectC) -> Int64
  r.w.to_i64 * r.h.to_i64
end

def rect_translate(mut r: RectC, dx: Int32, dy: Int32)
  r.x = r.x + dx
  r.y = r.y + dy
end
"#;
    let obj = build_library_object(
        &dir,
        "rect_dm",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let c_harness = dir.write(
        "rect_main.c",
        r#"
#include <stdint.h>
#include <stdio.h>
typedef struct RectC { int32_t x, y, w, h; } RectC;
extern int64_t dm_fn_rect_area(const RectC *r);
extern void dm_fn_rect_translate(RectC *r, int32_t dx, int32_t dy);
int main(void) {
    RectC r = { 5, 10, 8, 9 };
    int64_t a = dm_fn_rect_area(&r);
    dm_fn_rect_translate(&r, 3, -4);
    printf("%lld,%d,%d\n", (long long)a, r.x, r.y);
    return 0;
}
"#,
    );
    let exe = dir.file("rect_exe");
    run_tool(
        "clang",
        &[
            "-O2",
            c_harness.to_str().unwrap(),
            obj.obj.to_str().unwrap(),
            "-o",
            exe.to_str().unwrap(),
        ],
    );
    assert_eq!(run_bin(&exe).trim(), "72,8,6");
}

#[test]
fn abi_41_full_lto_merges_and_inlines_user_c_source_bitcode() {
    let dir = TestDir::new("abi_full_lto_c");
    let c_src = r#"
#include <stdint.h>
int64_t c_triple_plus_one(int64_t x) { return x * 3 + 1; }
"#;
    let c_path = dir.write("helper.c", c_src);
    let dm_src = r#"
module FullLtoC

extern_spec("h")
  def c_triple_plus_one(x: Int64) -> Int64
end

trusted(reason: "test Full-LTO cross-language C bitcode inlining")
def main -> Int64
  puts h.c_triple_plus_one(13)
  0
end
"#;
    let built = build_native_with_dm(
        &dir,
        "lto_c",
        dm_src,
        &["-O3", "--lto", "full", "--c-src", c_path.to_str().unwrap()],
    );
    // Under Full LTO, clang compiles helper.c to LLVM bitcode, llvm-link merges it,
    // and opt inlines + constant-folds `c_triple_plus_one(13)` -> `40`!
    assert!(
        built.opt_ll.contains("i64 40"),
        "expected Full-LTO cross-language constant fold to 40 in post-opt IR:\n{}",
        built.opt_ll
    );
    assert_eq!(run_bin(&built.bin).trim(), "40");
}

#[test]
fn abi_42_nested_repr_c_structs_and_mut_borrow_roundtrip() {
    let dir = TestDir::new("abi_nested_c");
    let c_src = r#"
#include <stdint.h>
typedef struct PtC { double x; double y; } PtC;
typedef struct SegC { PtC a; PtC b; } SegC;

double seg_dx_plus_dy(const SegC *s) {
    return (s->b.x - s->a.x) + (s->b.y - s->a.y);
}

void seg_shift(SegC *s, double dx, double dy) {
    s->a.x += dx; s->b.x += dx;
    s->a.y += dy; s->b.y += dy;
}
"#;
    let c_path = dir.write("seg.c", c_src);
    let dm_src = r##"
module NestedC

#[repr(C)]
struct PtC
  x: Float64
  y: Float64
end

#[repr(C)]
struct SegC
  a: PtC
  b: PtC
end

extern_spec("geo")
  def seg_dx_plus_dy(s: SegC) -> Float64
  def seg_shift(mut s: SegC, dx: Float64, dy: Float64)
end

trusted(reason: "test nested repr(C) structs with mut borrow")
def main -> Int64
  s = SegC.new(a: PtC.new(x: 1.0, y: 2.0), b: PtC.new(x: 4.0, y: 6.0))
  d1 = geo.seg_dx_plus_dy(s)
  geo.seg_shift(mut s, 10.0, 20.0)
  d2 = geo.seg_dx_plus_dy(s)
  puts "#{d1},#{d2},#{s.a.x},#{s.b.y}"
  0
end
"##;
    let built = build_native_with_dm(
        &dir,
        "nested_c",
        dm_src,
        &["-O2", "--c-src", c_path.to_str().unwrap()],
    );
    assert_eq!(run_bin(&built.bin).trim(), "7,7,11,26");
}

#[test]
fn elf_43_cross_target_arm64_and_riscv64_object_headers() {
    let dir = TestDir::new("elf_cross");
    let src = r#"
module CrossMod
def add3(a: Int64, b: Int64, c: Int64) -> Int64
  a + b + c
end
"#;
    let dm_path = dir.write("cross.dm", src);
    let arm_o = dir.file("cross_arm64.o");
    let rv_o = dir.file("cross_rv64.o");

    let out_arm = run_dm(&[
        "build",
        "-O2",
        "--target",
        "arm64",
        "-o",
        arm_o.to_str().unwrap(),
        dm_path.to_str().unwrap(),
    ]);
    assert!(out_arm.status.success(), "arm64 build failed:\n{}", String::from_utf8_lossy(&out_arm.stderr));
    let hdr_arm = run_tool("readelf", &["-h", arm_o.to_str().unwrap()]);
    assert!(hdr_arm.contains("ELF64") && hdr_arm.contains("AArch64") && hdr_arm.contains("REL"));

    let out_rv = run_dm(&[
        "build",
        "-O2",
        "--target",
        "riscv64",
        "-o",
        rv_o.to_str().unwrap(),
        dm_path.to_str().unwrap(),
    ]);
    assert!(out_rv.status.success(), "riscv64 build failed:\n{}", String::from_utf8_lossy(&out_rv.stderr));
    let hdr_rv = run_tool("readelf", &["-h", rv_o.to_str().unwrap()]);
    assert!(hdr_rv.contains("ELF64") && hdr_rv.contains("RISC-V") && hdr_rv.contains("REL"));
}

// ============================================================================
// SECTION 3: C FFI, `extern_spec`, `trusted(reason: "...")`, `dm audit`
// ============================================================================

#[test]
fn ffi_44_libc_strlen_and_cstr_zero_alloc() {
    let dir = TestDir::new("ffi_strlen");
    let src = r##"
module FfiStrlen

import std.os.ffi

extern_spec("libc")
  def strlen(s: CStr) -> Size
end

def main -> Int64
  s1 = "Demantoid"
  s2 = ""
  s3 = "   hello world   ".trim
  l1 = trusted(reason: "s1.as_cstr is NUL-terminated") { libc.strlen(s1.as_cstr) }
  l2 = trusted(reason: "s2.as_cstr is NUL-terminated") { libc.strlen(s2.as_cstr) }
  l3 = StdOsFfi.c_strlen(s3)
  puts "#{l1},#{l2},#{l3}"
  0
end
"##;
    let built = build_native_with_dm(&dir, "strlen", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "9,0,11");
}

#[test]
fn ffi_45_libc_memcmp_and_memchr() {
    let dir = TestDir::new("ffi_memcmp_memchr");
    let src = r##"
module FfiMem

import std.os.ffi

extern_spec("libc")
  def memcmp(a: RawPtr, b: RawPtr, n: Size) -> Int32
  def memchr(s: RawPtr, c: Int32, n: Size) -> RawPtr
end

def main -> Int64
  a = "abcdef".bytes
  b = "abcxyz".bytes
  eq3 = trusted(reason: "n=3 <= 6") { libc.memcmp(a.as_ptr, b.as_ptr, 3_u64) }
  lt6 = trusted(reason: "n=6 <= 6") { libc.memcmp(a.as_ptr, b.as_ptr, 6_u64) }
  std_eq = StdOsFfi.c_memcmp(a, b, 3_u64)
  found = trusted(reason: "a valid for 6 bytes") { libc.memchr(a.as_ptr, 100_i32, 6_u64) }
  missed = trusted(reason: "a valid for 6 bytes") { libc.memchr(a.as_ptr, 122_i32, 6_u64) }
  off = StdOsFfi.ptr_to_u64(found) - StdOsFfi.ptr_to_u64(a.as_ptr)
  puts "#{eq3 == 0_i32},#{lt6 < 0_i32},#{std_eq == 0_i32},#{!Ffi.null?(found)},#{off},#{Ffi.null?(missed)}"
  0
end
"##;
    let built = build_native_with_dm(&dir, "memcmp_chr", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "true,true,true,true,3,true");
}

#[test]
fn ffi_46_libc_abs_and_atoi() {
    let dir = TestDir::new("ffi_abs_atoi");
    let src = r##"
module FfiAbsAtoi

import std.os.ffi

def main -> Int64
  a1 = StdOsFfi.c_abs(-12345_i32)
  a2 = StdOsFfi.c_abs(0_i32)
  a3 = StdOsFfi.c_abs(77_i32)
  n1 = StdOsFfi.c_atoi("42")
  n2 = StdOsFfi.c_atoi("  -987")
  n3 = StdOsFfi.c_atoi("0")
  puts "#{a1},#{a2},#{a3},#{n1},#{n2},#{n3}"
  0
end
"##;
    let built = build_native_with_dm(&dir, "abs_atoi", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "12345,0,77,42,-987,0");
}

#[test]
fn ffi_47_libc_memset_memmove_and_typed_rawptr_io() {
    let dir = TestDir::new("ffi_memmove_io");
    let src = r#"
module FfiRawIo

import std.os.ffi

trusted(reason: "test libc memset/memmove and typed rawptr IO")
def main -> Int64
  buf = StdOsFfi.alloc(32_u64)
  assert(!StdOsFfi.null?(buf))
  defer do
    StdOsFfi.free(buf)
  end

  StdOsFfi.memset!(buf, 0xAA_u8, 32_u64)
  assert(StdOsFfi.read_u8(buf, 0_u64) == 0xAA_u8)
  assert(StdOsFfi.read_u8(buf, 31_u64) == 0xAA_u8)

  StdOsFfi.write_u8!(buf, 0_u64, 0x11_u8)
  StdOsFfi.write_u16!(buf, 2_u64, 0x2233_u16)
  StdOsFfi.write_u32!(buf, 4_u64, 0x4455_6677_u32)
  StdOsFfi.write_u64!(buf, 8_u64, 0x0102_0304_0506_0708_u64)

  assert(StdOsFfi.read_u8(buf, 0_u64) == 0x11_u8)
  assert(StdOsFfi.read_u16(buf, 2_u64) == 0x2233_u16)
  assert(StdOsFfi.read_u32(buf, 4_u64) == 0x4455_6677_u32)
  assert(StdOsFfi.read_u64(buf, 8_u64) == 0x0102_0304_0506_0708_u64)

  # Overlapping memmove: copy bytes [8..16) -> [10..18)
  dst = StdOsFfi.ptr_add(buf, 10_u64)
  src_p = StdOsFfi.ptr_add(buf, 8_u64)
  StdOsFfi.memmove!(dst, src_p, 8_u64)
  moved = StdOsFfi.read_u64(buf, 10_u64)
  puts moved == 0x0102_0304_0506_0708_u64
  0
end
"#;
    let built = build_native_with_dm(&dir, "raw_io", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "true");
}

#[test]
fn ffi_48_extern_alias_as_renames_c_symbol() {
    let dir = TestDir::new("ffi_alias");
    let src = r##"
module FfiAlias

extern_spec("libc")
  def custom_len_fn(s: CStr) -> Size as "strlen"
  def custom_abs_fn(x: Int32) -> Int32 as "abs"
end

def main -> Int64
  a = trusted(reason: "aliased strlen") { libc.custom_len_fn("hello".as_cstr) }
  b = trusted(reason: "aliased abs") { libc.custom_abs_fn(-99_i32) }
  puts "#{a},#{b}"
  0
end
"##;
    let built = build_native_with_dm(&dir, "alias", src, &["-O2"]);
    assert!(built.unopt_ll.contains("declare i64 @strlen(ptr)"));
    assert!(built.unopt_ll.contains("declare i32 @abs(i32)"));
    assert!(!built.unopt_ll.contains("@custom_len_fn"));
    assert_eq!(run_bin(&built.bin).trim(), "5,99");
}

#[test]
fn ffi_49_raii_drop_and_defer_cleanup_with_c_handle_counter() {
    let dir = TestDir::new("ffi_raii_cleanup");
    let c_src = r#"
#include <stdint.h>
#include <stdlib.h>

static int64_t g_live_handles = 0;

void *res_open(int64_t id) {
    int64_t *p = (int64_t *)malloc(sizeof(int64_t));
    *p = id;
    g_live_handles += 1;
    return p;
}

int64_t res_id(void *p) { return p ? *(int64_t *)p : -1; }

void res_close(void *p) {
    if (p) {
        free(p);
        g_live_handles -= 1;
    }
}

int64_t res_live_count(void) { return g_live_handles; }
"#;
    let c_path = dir.write("res.c", c_src);
    let dm_src = r##"
module FfiRaii

extern_spec("reslib")
  def res_open(id: Int64) -> RawPtr
  def res_id(p: RawPtr) -> Int64
  def res_close(p: RawPtr)
  def res_live_count -> Int64
end

struct Handle
  raw: RawPtr
end

impl Drop for Handle
  def drop!
    if !Ffi.null?(@raw)
      p = @raw
      @raw = Ffi.null
      trusted(reason: "Drop closes owned C resource once") { reslib.res_close(p) }
    end
  end
end

def early_return_scope(flag: Bool) -> Int64
  h = Handle.new(raw: trusted(reason: "open owned C resource") { reslib.res_open(77) })
  raw2 = trusted(reason: "open deferred C resource") { reslib.res_open(88) }
  defer do
    trusted(reason: "defer closes raw2 on every exit") { reslib.res_close(raw2) }
  end
  return trusted(reason: "read valid handle") { reslib.res_id(h.raw) } if flag
  0
end

def main -> Int64
  v = early_return_scope(true)
  live = trusted(reason: "read live handle count") { reslib.res_live_count }
  puts "#{v},#{live}"
  0
end
"##;
    let built = build_native_with_dm(
        &dir,
        "raii_c",
        dm_src,
        &["-O2", "--c-src", c_path.to_str().unwrap()],
    );
    assert_eq!(run_bin(&built.bin).trim(), "77,0");
}

#[test]
fn ffi_50_null_safety_rawptr_and_cstr_helpers() {
    let dir = TestDir::new("ffi_null_safe");
    let src = r#"
module FfiNullSafe

import std.os.ffi

trusted(reason: "test null-safety of rawptr and cstr helpers")
def main -> Int64
  n = StdOsFfi.null
  assert(StdOsFfi.null?(n))
  assert(StdOsFfi.from_cstr(n) == "")
  assert(StdOsFfi.cstr_len(n) == 0_u64)
  assert(StdOsFfi.bytes_from_ptr(n, 16_u64).size == 0_u64)
  assert(StdOsFfi.string_from_ptr(n, 16_u64) == "")
  assert(StdOsFfi.read_u64(n, 0_u64) == 0_u64)
  # Round-trip non-zero address without dereferencing
  p = StdOsFfi.u64_to_ptr(0x1000_u64)
  p2 = StdOsFfi.ptr_add(p, 0x40_u64)
  assert(StdOsFfi.ptr_to_u64(p2) == 0x1040_u64)
  puts "NULL_SAFE_OK"
  0
end
"#;
    let built = build_native_with_dm(&dir, "null_safe", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "NULL_SAFE_OK");
}

#[test]
fn ffi_51_extern_spec_with_contracts_verified_and_assumed() {
    let dir = TestDir::new("ffi_extern_contracts");
    let src = r#"
module FfiVerifiedContract

extern_spec("libc")
  def c_abs(x: Int32) -> Int32 as "abs"
    ensures result >= 0_i32
  end
end

def main -> Int64
  v = trusted(reason: "libc abs on safe non-INT_MIN input") { libc.c_abs(-55_i32) }
  puts v
  0
end
"#;
    let built = build_native_with_dm(&dir, "ext_contract", src, &["--verified", "-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "55");
}

#[test]
fn ffi_52_extern_spec_auto_link_libm() {
    let dir = TestDir::new("ffi_libm");
    let src = r#"
module FfiLibm

extern_spec("libm", link: "m")
  def c_hypot(x: Float64, y: Float64) -> Float64 as "hypot"
end

def main -> Int64
  h = trusted(reason: "pure libm hypot") { libm.c_hypot(3.0, 4.0) }
  puts h
  0
end
"#;
    let built = build_native_with_dm(&dir, "libm", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "5");
}

#[test]
fn audit_53_safe_verified_module_reports_zero_tcb_entries() {
    let dir = TestDir::new("audit_safe");
    let dm = dir.write(
        "safe.dm",
        r#"
module PureSafeAudit

verified total def clamp(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures res >= lo && res <= hi
  if x < lo
    lo
  elsif x > hi
    hi
  else
    x
  end
end
"#,
    );
    let out = run_dm(&["audit", dm.to_str().unwrap()]);
    assert!(out.status.success(), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("module=PureSafeAudit"), "stdout:\n{stdout}");
    assert!(stdout.contains("verified functions: 1"), "stdout:\n{stdout}");
    assert!(stdout.contains("total functions:    1"), "stdout:\n{stdout}");
    assert!(stdout.contains("trusted/extern TCB: 0 entries"), "stdout:\n{stdout}");
    assert!(stdout.contains("specs.lock hash:"), "stdout:\n{stdout}");
}

#[test]
fn audit_54_trusted_fn_and_trusted_block_list_exact_reasons() {
    let dir = TestDir::new("audit_trusted");
    let dm = dir.write(
        "trusted_audit.dm",
        r#"
module TrustedAuditMod

trusted(reason: "direct hardware register read") def hw_read -> Int64
  42
end

def wrapper -> Int64
  trusted(reason: "audited wrapper calling hw_read") do
    hw_read
  end
end
"#,
    );
    let out = run_dm(&["audit", dm.to_str().unwrap()]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("trusted/extern TCB: 2 entries"), "stdout:\n{stdout}");
    assert!(stdout.contains("[trusted_fn]"), "stdout:\n{stdout}");
    assert!(stdout.contains("direct hardware register read"), "stdout:\n{stdout}");
    assert!(stdout.contains("[trusted_block]"), "stdout:\n{stdout}");
    assert!(stdout.contains("audited wrapper calling hw_read"), "stdout:\n{stdout}");
}

#[test]
fn audit_55_extern_spec_entries_reported_accurately() {
    let dir = TestDir::new("audit_extern");
    let dm = dir.write(
        "extern_audit.dm",
        r#"
module ExternAuditMod

extern_spec("libc")
  def strlen(s: CStr) -> Size
  def abs(x: Int32) -> Int32
end

def main -> Int64
  0
end
"#,
    );
    let out = run_dm(&["audit", dm.to_str().unwrap()]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("trusted/extern TCB: 2 entries"), "stdout:\n{stdout}");
    assert!(stdout.contains("[extern_spec] libc::strlen"), "stdout:\n{stdout}");
    assert!(stdout.contains("[extern_spec] libc::abs"), "stdout:\n{stdout}");
}

#[test]
fn audit_56_json_output_schema_and_escaping() {
    let dir = TestDir::new("audit_json");
    let dm = dir.write(
        "json_audit.dm",
        r#"
module JsonAuditMod

extern_spec("libc")
  def abs(x: Int32) -> Int32
end

def call_abs(x: Int32) -> Int32
  trusted(reason: "calls libc \"abs\" safely") do
    libc.abs(x)
  end
end
"#,
    );
    let out = run_dm(&["audit", "--json", dm.to_str().unwrap()]);
    assert!(out.status.success());
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.contains("\"module\": \"JsonAuditMod\""), "json:\n{json}");
    assert!(json.contains("\"specs_hash\": \""), "json:\n{json}");
    assert!(json.contains("\"tcb_entries\": ["), "json:\n{json}");
    assert!(json.contains("\"kind\": \"extern_spec\""), "json:\n{json}");
    assert!(json.contains("\"kind\": \"trusted_block\""), "json:\n{json}");
    assert!(json.contains("calls libc \\\"abs\\\" safely"), "json:\n{json}");
}

#[test]
fn audit_57_includes_imported_std_module_tcb_entries() {
    let dir = TestDir::new("audit_imported");
    let dm = dir.write(
        "imp_audit.dm",
        r#"
module ImpAuditMod

import std.os.ffi

def main -> Int64
  _ = StdOsFfi.c_abs(-1_i32)
  0
end
"#,
    );
    let out = run_dm(&["audit", dm.to_str().unwrap()]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("[extern_spec] libc::ffi_c_strlen"), "stdout:\n{stdout}");
    assert!(stdout.contains("[trusted_block]"), "stdout:\n{stdout}");
}

#[test]
fn audit_58_specs_lock_detects_contract_and_tcb_tampering() {
    let dir = TestDir::new("audit_lock");
    let v1 = r#"
module LockMod

verified total def inc_pos(x: Int64) -> res: Int64
  requires x >= 0 && x < 1000000
  ensures res > 0
  x + 1
end
"#;
    let dm = dir.write("lock_mod.dm", v1);
    let lock = dir.file("specs.lock");

    let out1 = run_dm(&[
        "verify",
        "--lock-specs",
        lock.to_str().unwrap(),
        dm.to_str().unwrap(),
    ]);
    assert!(out1.status.success(), "lock-specs failed:\n{}", String::from_utf8_lossy(&out1.stderr));

    let out_ok = run_dm(&[
        "verify",
        "--check-lock",
        lock.to_str().unwrap(),
        dm.to_str().unwrap(),
    ]);
    assert!(out_ok.status.success());
    assert!(String::from_utf8_lossy(&out_ok.stdout).contains("LOCK OK"));

    // Modify contract -> --check-lock must reject immediately!
    let v2 = v1.replace("ensures res > 0", "ensures res >= 0");
    fs::write(&dm, v2).unwrap();
    let out_fail = run_dm(&[
        "verify",
        "--check-lock",
        lock.to_str().unwrap(),
        dm.to_str().unwrap(),
    ]);
    assert!(!out_fail.status.success());
    assert!(String::from_utf8_lossy(&out_fail.stderr).contains("specs.lock mismatch"));
}

#[test]
fn ffi_59_example_06_slab_allocator_parses_and_audits() {
    let ex = repo_root().join("examples/06_slab_allocator_and_ffi.dm");
    let parse_out = run_dm(&["parse", ex.to_str().unwrap()]);
    assert!(
        parse_out.status.success(),
        "dm parse example 06 failed:\n{}",
        String::from_utf8_lossy(&parse_out.stderr)
    );
    let check_out = run_dm(&["check", ex.to_str().unwrap()]);
    assert!(
        check_out.status.success(),
        "dm check example 06 failed:\n{}",
        String::from_utf8_lossy(&check_out.stderr)
    );
    let audit_out = run_dm(&["audit", ex.to_str().unwrap()]);
    assert!(audit_out.status.success());
    let stdout = String::from_utf8_lossy(&audit_out.stdout);
    assert!(stdout.contains("[extern_spec] libc::open"), "stdout:\n{stdout}");
    assert!(stdout.contains("[extern_spec] libc::read"), "stdout:\n{stdout}");
    assert!(stdout.contains("[extern_spec] libc::close"), "stdout:\n{stdout}");
    assert!(stdout.contains("POSIX open with validated NUL-terminated CStr"), "stdout:\n{stdout}");
    assert!(stdout.contains("Closing owned valid fd"), "stdout:\n{stdout}");
}

// ============================================================================
// SECTION 4: ATOMICS & MEMORY ORDERINGS (RUNTIME + LLVM IR + x86_64 + ARM64)
// ============================================================================

#[test]
fn atomic_60_atomic_i64_all_ops_and_five_orderings_runtime() {
    let dir = TestDir::new("atomic_i64_all");
    let src = r#"
module AtomicI64All

import std.sync.atomic

def main -> Int64
  a = AtomicI64.new(10)
  assert(a.load == 10)
  assert(a.load_ord(ORDER_RELAXED) == 10)
  assert(a.load_ord(ORDER_ACQUIRE) == 10)
  assert(a.load_ord(ORDER_SEQ_CST) == 10)

  a.store!(20)
  assert(a.load == 20)
  a.store_ord!(25, ORDER_RELAXED)
  assert(a.load_ord(ORDER_ACQUIRE) == 25)
  a.store_ord!(30, ORDER_RELEASE)
  assert(a.load_ord(ORDER_SEQ_CST) == 30)

  prev_swap = a.swap!(40)
  assert(prev_swap == 30 && a.load == 40)
  prev_swap2 = a.swap_ord!(50, ORDER_ACQ_REL)
  assert(prev_swap2 == 40 && a.load == 50)

  assert(a.fetch_add!(7) == 50 && a.load == 57)
  assert(a.fetch_add_ord!(3, ORDER_RELAXED) == 57 && a.load == 60)
  assert(a.fetch_sub!(10) == 60 && a.load == 50)
  assert(a.fetch_sub_ord!(2, ORDER_ACQ_REL) == 50 && a.load == 48)

  # Bitwise RMW: 48 = 0b110000
  assert(a.fetch_or!(0b001010) == 48 && a.load == 0b111010)
  assert(a.fetch_and!(0b101110) == 0b111010 && a.load == 0b101010)
  assert(a.fetch_xor!(0b001111) == 0b101010 && a.load == 0b100101)

  ok1 = a.compare_exchange!(0b100101, 100)
  ok2 = a.compare_exchange!(0b100101, 200)
  ok3 = a.compare_exchange_ord!(100, 123, ORDER_ACQ_REL)
  assert(ok1 && !ok2 && ok3 && a.load == 123)

  StdSyncAtomic.fence!(ORDER_RELAXED)
  StdSyncAtomic.fence!(ORDER_ACQUIRE)
  StdSyncAtomic.fence!(ORDER_RELEASE)
  StdSyncAtomic.fence!(ORDER_ACQ_REL)
  StdSyncAtomic.fence!(ORDER_SEQ_CST)
  StdSyncAtomic.fence_acquire
  StdSyncAtomic.fence_release
  StdSyncAtomic.fence_seq_cst

  a.close!
  puts "ATOMIC_I64_ALL_OK"
  0
end
"#;
    let built = build_native_with_dm(&dir, "ai64", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "ATOMIC_I64_ALL_OK");
}

#[test]
fn atomic_61_atomic_bool_all_ops_and_orderings_runtime() {
    let dir = TestDir::new("atomic_bool");
    let src = r#"
module AtomicBoolTest

import std.sync.atomic

def main -> Int64
  b = AtomicBool.new(false)
  assert(!b.load)
  assert(!b.load_ord(ORDER_RELAXED))
  b.store_ord!(true, ORDER_RELEASE)
  assert(b.load_ord(ORDER_ACQUIRE))
  prev = b.swap!(false)
  assert(prev && !b.load)
  assert(!b.compare_exchange!(true, false))
  assert(b.compare_exchange!(false, true))
  assert(b.load)
  b.store!(false)
  assert(!b.load)
  b.close!
  puts "ATOMIC_BOOL_OK"
  0
end
"#;
    let built = build_native_with_dm(&dir, "abool", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "ATOMIC_BOOL_OK");
}

#[test]
fn atomic_62_atomic_u64_and_i32_native_ops_runtime() {
    let dir = TestDir::new("atomic_u64_i32");
    let src = r#"
module AtomicU64I32

import std.sync.atomic

def main -> Int64
  u = AtomicU64.new(100_u64)
  assert(u.load == 100_u64)
  assert(u.load_acquire == 100_u64)
  assert(u.load_relaxed == 100_u64)
  assert(u.load_ord(ORDER_RELAXED) == 100_u64)
  u.store_relaxed!(200_u64)
  u.store_release!(300_u64)
  u.store_ord!(400_u64, ORDER_SEQ_CST)
  assert(u.swap!(0xF0_u64) == 400_u64)
  assert(u.fetch_add!(0x0F_u64) == 0xF0_u64 && u.load == 0xFF_u64)
  assert(u.fetch_sub!(0x05_u64) == 0xFF_u64 && u.load == 0xFA_u64)
  assert(u.fetch_and!(0x0F_u64) == 0xFA_u64 && u.load == 0x0A_u64)
  assert(u.fetch_or!(0x50_u64) == 0x0A_u64 && u.load == 0x5A_u64)
  assert(u.fetch_xor!(0xFF_u64) == 0x5A_u64 && u.load == 0xA5_u64)
  assert(u.compare_exchange!(0xA5_u64, 999_u64) && u.load == 999_u64)
  u.close!

  i = AtomicI32.new(10_i32)
  assert(i.load_acquire == 10_i32 && i.load_relaxed == 10_i32)
  i.store_release!(20_i32)
  assert(i.fetch_add!(5_i32) == 20_i32 && i.fetch_sub!(3_i32) == 25_i32)
  assert(i.swap!(42_i32) == 22_i32)
  assert(i.compare_exchange!(42_i32, 77_i32) && i.load == 77_i32)
  i.close!

  puts "ATOMIC_U64_I32_OK"
  0
end
"#;
    let built = build_native_with_dm(&dir, "au64_i32", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "ATOMIC_U64_I32_OK");
}

#[test]
fn atomic_63_inline_zero_alloc_atomics_runtime() {
    let dir = TestDir::new("atomic_inline");
    let src = r#"
module InlineAtomics

import std.sync.atomic

def main -> Int64
  a64 = InlineAtomicI64.new(5)
  assert(a64.load == 5 && a64.load_acquire == 5 && a64.load_relaxed == 5)
  a64.store_release!(12)
  assert(a64.fetch_add!(8) == 12 && a64.fetch_sub!(4) == 20)
  assert(a64.fetch_or!(0xF0) == 16 && a64.fetch_and!(0x1F) == 0xF0)
  assert(a64.fetch_xor!(0x05) == 0x10 && a64.swap!(99) == 0x15)
  assert(a64.compare_exchange!(99, 101) && a64.load == 101)

  u64 = InlineAtomicU64.new(10_u64)
  assert(u64.fetch_add!(5_u64) == 10_u64 && u64.load == 15_u64)

  i32 = InlineAtomicI32.new(3_i32)
  assert(i32.fetch_add!(4_i32) == 3_i32 && i32.load == 7_i32)

  ab = InlineAtomicBool.new(false)
  assert(!ab.swap!(true) && ab.load_acquire)
  assert(ab.compare_exchange!(true, false) && !ab.load_relaxed)

  puts "INLINE_ATOMICS_OK"
  0
end
"#;
    let built = build_native_with_dm(&dir, "inline_at", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "INLINE_ATOMICS_OK");
}

#[test]
fn atomic_64_u128_16byte_aligned_aba_free_runtime() {
    let dir = TestDir::new("atomic_u128");
    let src = r#"
module Atomic128Test

import std.sync.atomic
import std.os.ffi

def main -> Int64
  v0 = AtomicU128.pack(0x1122_3344_5566_7788_u64, 1_u64)
  v1 = AtomicU128.pack(0xAABB_CCDD_EEFF_0011_u64, 2_u64)
  cell = AtomicU128.new(v0)
  addr = StdOsFfi.ptr_to_u64(Mem.addr_of(cell))
  assert(addr % 16_u64 == 0_u64)
  assert(cell.load == v0 && cell.load_acquire == v0 && cell.load_relaxed == v0)
  assert(AtomicU128.unpack_lo(cell.load) == 0x1122_3344_5566_7788_u64)
  assert(AtomicU128.unpack_hi(cell.load) == 1_u64)

  assert(!cell.compare_exchange!(v1, v0))
  assert(cell.compare_exchange!(v0, v1))
  assert(cell.load == v1)

  prev = cell.swap!(v0)
  assert(prev == v1 && cell.load == v0)
  cell.store_release!(v1)
  assert(cell.load_acquire == v1)
  puts "ATOMIC_U128_OK"
  0
end
"#;
    let built = build_native_with_dm(&dir, "a128", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "ATOMIC_U128_OK");
}

#[test]
fn atomic_65_multithreaded_task_scope_exact_contention_sum() {
    let dir = TestDir::new("atomic_mt");
    let src = r#"
module AtomicMt

import std.sync.atomic

def worker_inc(p: RawPtr, count: Int64) -> Int64
  i = 0
  while i < count
    _ = Atomic.fetch_add_i64(p, 1)
    i += 1
  end
  count
end

def main -> Int64
  cell = AtomicI64.new(0)
  p = cell.ptr
  n = 10000
  task_scope do |s|
    t1 = s.spawn { worker_inc(p, n) }
    t2 = s.spawn { worker_inc(p, n) }
    t3 = s.spawn { worker_inc(p, n) }
    t4 = s.spawn { worker_inc(p, n) }
    _ = t1.join + t2.join + t3.join + t4.join
  end
  puts cell.load
  0
end
"#;
    let built = build_native_with_dm(&dir, "atomic_mt", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "40000");
}

#[test]
fn atomic_66_llvm_ir_load_orderings_monotonic_acquire_seq_cst() {
    let dir = TestDir::new("atomic_ir_loads");
    let src = r#"
module IrLoads

def ld_rel(p: RawPtr) -> Int64
  Atomic.load_i64_relaxed(p)
end

def ld_acq(p: RawPtr) -> Int64
  Atomic.load_i64_acquire(p)
end

def ld_sc(p: RawPtr) -> Int64
  Atomic.load_i64(p)
end

def ld32_acq(p: RawPtr) -> Int32
  Atomic.load_i32_acquire(p)
end
"#;
    let obj = build_library_object(
        &dir,
        "ir_loads",
        src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    assert!(obj.opt_ll.contains("load atomic i64, ptr %arg_p monotonic, align 8"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("load atomic i64, ptr %arg_p acquire, align 8"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("load atomic i64, ptr %arg_p seq_cst, align 8"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("load atomic i32, ptr %arg_p acquire, align 4"), "IR:\n{}", obj.opt_ll);
}

#[test]
fn atomic_67_llvm_ir_store_orderings_monotonic_release_seq_cst() {
    let dir = TestDir::new("atomic_ir_stores");
    let src = r#"
module IrStores

def st_rlx(p: RawPtr, v: Int64)
  Atomic.store_i64_relaxed(p, v)
end

def st_rel(p: RawPtr, v: Int64)
  Atomic.store_i64_release(p, v)
end

def st_sc(p: RawPtr, v: Int64)
  Atomic.store_i64(p, v)
end
"#;
    let obj = build_library_object(
        &dir,
        "ir_stores",
        src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    assert!(obj.opt_ll.contains("store atomic i64 %arg_v, ptr %arg_p monotonic, align 8"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("store atomic i64 %arg_v, ptr %arg_p release, align 8"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("store atomic i64 %arg_v, ptr %arg_p seq_cst, align 8"), "IR:\n{}", obj.opt_ll);
}

#[test]
fn atomic_68_llvm_ir_rmw_cmpxchg_and_fences() {
    let dir = TestDir::new("atomic_ir_rmw");
    let src = r#"
module IrRmw

def do_add(p: RawPtr, d: Int64) -> Int64
  Atomic.fetch_add_i64(p, d)
end

def do_sub(p: RawPtr, d: Int64) -> Int64
  Atomic.fetch_sub_i64(p, d)
end

def do_xchg(p: RawPtr, v: Int64) -> Int64
  Atomic.exchange_i64(p, v)
end

def do_cas(p: RawPtr, e: Int64, d: Int64) -> Bool
  Atomic.cas_i64(p, e, d)
end

def f_acq
  Atomic.fence_acquire()
end

def f_rel
  Atomic.fence_release()
end

def f_sc
  Atomic.fence_seq_cst()
end

def f_comp
  Mem.compiler_fence()
end
"#;
    let obj = build_library_object(
        &dir,
        "ir_rmw",
        src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    assert!(obj.opt_ll.contains("atomicrmw add ptr %arg_p, i64 %arg_d seq_cst, align 8"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("atomicrmw sub ptr %arg_p, i64 %arg_d seq_cst, align 8"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("atomicrmw xchg ptr %arg_p, i64 %arg_v seq_cst, align 8"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("cmpxchg ptr %arg_p, i64 %arg_e, i64 %arg_d seq_cst seq_cst, align 8"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("fence acquire"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("fence release"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("fence seq_cst"), "IR:\n{}", obj.opt_ll);
    assert!(obj.opt_ll.contains("fence syncscope(\"singlethread\") seq_cst"), "IR:\n{}", obj.opt_ll);
}

#[test]
fn atomic_69_x86_64_disasm_tso_acquire_release_vs_seq_cst_store() {
    let dir = TestDir::new("atomic_x86_tso");
    let src = r#"
module X86Tso

def ld_acq(p: RawPtr) -> Int64
  Atomic.load_i64_acquire(p)
end

def st_rel(p: RawPtr, v: Int64)
  Atomic.store_i64_release(p, v)
end

def st_sc(p: RawPtr, v: Int64)
  Atomic.store_i64(p, v)
end
"#;
    let obj = build_library_object(
        &dir,
        "x86_tso",
        src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d_acq = disasm_symbol(&obj.obj, "dm_fn_ld_acq");
    let d_rel = disasm_symbol(&obj.obj, "dm_fn_st_rel");
    let d_sc = disasm_symbol(&obj.obj, "dm_fn_st_sc");

    // On x86_64 TSO: acquire load & release store compile to plain mov (no lock/mfence!)
    assert!(d_acq.contains("movq") && !d_acq.contains("lock") && !d_acq.contains("mfence"), "ld_acq:\n{d_acq}");
    assert!(d_rel.contains("movq") && !d_rel.contains("lock") && !d_rel.contains("mfence"), "st_rel:\n{d_rel}");
    // On x86_64: seq_cst store requires xchg (or mov + mfence/lock)
    assert!(
        d_sc.contains("xchgq") || d_sc.contains("mfence") || d_sc.contains("lock"),
        "st_sc must emit xchgq/mfence/lock:\n{d_sc}"
    );
}

#[test]
fn atomic_70_x86_64_disasm_lock_xadd_xchg_and_lock_cmpxchg() {
    let dir = TestDir::new("atomic_x86_rmw");
    let src = r#"
module X86Rmw

def fa(p: RawPtr, d: Int64) -> Int64
  Atomic.fetch_add_i64(p, d)
end

def fs(p: RawPtr, d: Int64) -> Int64
  Atomic.fetch_sub_i64(p, d)
end

def ex(p: RawPtr, v: Int64) -> Int64
  Atomic.exchange_i64(p, v)
end

def cs(p: RawPtr, e: Int64, d: Int64) -> Bool
  Atomic.cas_i64(p, e, d)
end
"#;
    let obj = build_library_object(
        &dir,
        "x86_rmw",
        src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d_fa = disasm_symbol(&obj.obj, "dm_fn_fa");
    let d_fs = disasm_symbol(&obj.obj, "dm_fn_fs");
    let d_ex = disasm_symbol(&obj.obj, "dm_fn_ex");
    let d_cs = disasm_symbol(&obj.obj, "dm_fn_cs");

    assert!(d_fa.contains("lock") && d_fa.contains("xaddq"), "fa:\n{d_fa}");
    assert!(d_fs.contains("lock") && d_fs.contains("xaddq"), "fs:\n{d_fs}");
    assert!(d_ex.contains("xchgq"), "ex:\n{d_ex}");
    assert!(d_cs.contains("lock") && d_cs.contains("cmpxchgq"), "cs:\n{d_cs}");
}

#[test]
fn atomic_71_x86_64_disasm_fences() {
    let dir = TestDir::new("atomic_x86_fence");
    let src = r#"
module X86Fence

def f_acq
  Atomic.fence_acquire()
end

def f_rel
  Atomic.fence_release()
end

def f_sc
  Atomic.fence_seq_cst()
end
"#;
    let obj = build_library_object(
        &dir,
        "x86_fence",
        src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let d_acq = disasm_symbol(&obj.obj, "dm_fn_f_acq");
    let d_rel = disasm_symbol(&obj.obj, "dm_fn_f_rel");
    let d_sc = disasm_symbol(&obj.obj, "dm_fn_f_sc");

    assert!(!d_acq.contains("mfence") && !d_acq.contains("lock"), "f_acq on TSO:\n{d_acq}");
    assert!(!d_rel.contains("mfence") && !d_rel.contains("lock"), "f_rel on TSO:\n{d_rel}");
    assert!(
        d_sc.contains("mfence") || (d_sc.contains("lock") && d_sc.contains("or")),
        "f_sc must emit mfence or lock or:\n{d_sc}"
    );
}

#[test]
fn atomic_72_x86_64_disasm_u128_lock_cmpxchg16b() {
    let dir = TestDir::new("atomic_x86_cx16");
    let src = r#"
module X86Cx16

def cas128(p: RawPtr, e: UInt128, d: UInt128) -> Bool
  Atomic.cas_u128(p, e, d)
end
"#;
    let mut opts = CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64);
    opts.features.push("+cx16".to_string());
    let obj = build_library_object(&dir, "x86_cx16", src, opts);
    let d = disasm_symbol(&obj.obj, "dm_fn_cas128");
    assert!(
        d.contains("lock") && d.contains("cmpxchg16b"),
        "expected lock cmpxchg16b in x86_64 disasm:\n{d}"
    );
}

#[test]
fn atomic_73_arm64_disasm_ldar_stlr_vs_relaxed_ldr_str() {
    let dir = TestDir::new("atomic_arm64_ls");
    let src = r#"
module Arm64Ls

def ld_rlx(p: RawPtr) -> Int64
  Atomic.load_i64_relaxed(p)
end

def ld_acq(p: RawPtr) -> Int64
  Atomic.load_i64_acquire(p)
end

def ld_sc(p: RawPtr) -> Int64
  Atomic.load_i64(p)
end

def st_rlx(p: RawPtr, v: Int64)
  Atomic.store_i64_relaxed(p, v)
end

def st_rel(p: RawPtr, v: Int64)
  Atomic.store_i64_release(p, v)
end
"#;
    let obj = build_library_object(
        &dir,
        "arm64_ls",
        src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::Arm64),
    );
    let d_ld_rlx = disasm_symbol(&obj.obj, "dm_fn_ld_rlx");
    let d_ld_acq = disasm_symbol(&obj.obj, "dm_fn_ld_acq");
    let d_ld_sc = disasm_symbol(&obj.obj, "dm_fn_ld_sc");
    let d_st_rlx = disasm_symbol(&obj.obj, "dm_fn_st_rlx");
    let d_st_rel = disasm_symbol(&obj.obj, "dm_fn_st_rel");

    assert!(d_ld_rlx.contains("ldr\t") && !d_ld_rlx.contains("ldar") && !d_ld_rlx.contains("ldapr"), "ld_rlx:\n{d_ld_rlx}");
    assert!(
        d_ld_acq.contains("ldar\t") || d_ld_acq.contains("ldapr\t"),
        "ld_acq must emit ldar or ldapr on ARM64:\n{d_ld_acq}"
    );
    assert!(d_ld_sc.contains("ldar\t"), "ld_sc must emit ldar on ARM64:\n{d_ld_sc}");
    assert!(d_st_rlx.contains("str\t") && !d_st_rlx.contains("stlr"), "st_rlx:\n{d_st_rlx}");
    assert!(d_st_rel.contains("stlr\t"), "st_rel must emit stlr on ARM64:\n{d_st_rel}");
}

#[test]
fn atomic_74_arm64_disasm_lse_ldaddal_casal_and_dmb_fences() {
    let dir = TestDir::new("atomic_arm64_lse");
    let src = r#"
module Arm64Lse

def fa(p: RawPtr, d: Int64) -> Int64
  Atomic.fetch_add_i64(p, d)
end

def cs(p: RawPtr, e: Int64, d: Int64) -> Bool
  Atomic.cas_i64(p, e, d)
end

def f_sc
  Atomic.fence_seq_cst()
end

def f_acq
  Atomic.fence_acquire()
end
"#;
    let mut opts = CodegenOptions::for_level(OptLevel::O2, TargetArch::Arm64);
    opts.features.push("+lse".to_string());
    let obj = build_library_object(&dir, "arm64_lse", src, opts);

    let d_fa = disasm_symbol(&obj.obj, "dm_fn_fa");
    let d_cs = disasm_symbol(&obj.obj, "dm_fn_cs");
    let d_fsc = disasm_symbol(&obj.obj, "dm_fn_f_sc");
    let d_facq = disasm_symbol(&obj.obj, "dm_fn_f_acq");

    assert!(d_fa.contains("ldaddal"), "ARM64 +lse fetch_add must emit ldaddal:\n{d_fa}");
    assert!(d_cs.contains("casal"), "ARM64 +lse cas must emit casal:\n{d_cs}");
    assert!(d_fsc.contains("dmb\tish"), "ARM64 seq_cst fence must emit dmb ish:\n{d_fsc}");
    assert!(
        d_facq.contains("dmb\tishld") || d_facq.contains("dmb\tish"),
        "ARM64 acquire fence must emit dmb ishld/ish:\n{d_facq}"
    );
}

#[test]
fn atomic_75_clamp_order_verified_and_runtime_edges() {
    let dir = TestDir::new("atomic_clamp");
    let verify = run_dm(&["verify", "std/sync/atomic.dm"]);
    assert!(
        verify.status.success(),
        "dm verify std/sync/atomic.dm failed:\n{}",
        String::from_utf8_lossy(&verify.stderr)
    );
    let src = r##"
module ClampEdge

import std.sync.atomic

def main -> Int64
  puts "#{StdSyncAtomic.clamp_order(-5)},#{StdSyncAtomic.clamp_order(0)},#{StdSyncAtomic.clamp_order(3)},#{StdSyncAtomic.clamp_order(99)}"
  0
end
"##;
    let built = build_native_with_dm(&dir, "clamp", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "0,0,3,4");
}

// ============================================================================
// SECTION 5: `no_alloc` BOUNDARY ENFORCEMENT & ZERO-ALLOCATOR SYMBOL CHECKS
// ============================================================================

#[test]
fn no_alloc_76_rejects_dynamic_array_literal() {
    let src = r#"
module NoAllocArrLit
  no_alloc

  def bad -> Int64
    xs = [1, 2, 3]
    xs[0]
  end
"#;
    let errs = check_str(src).expect_err("dynamic array literal must be rejected in no_alloc");
    assert!(
        errs.iter().any(|e| e.message.contains("no_alloc")),
        "expected no_alloc diagnostic, got: {errs:?}"
    );
}

#[test]
fn no_alloc_77_rejects_array_new_and_with_capacity() {
    let src1 = r#"
module NoAllocArrNew
  no_alloc

  def bad -> Int64
    xs = Array[Int64].new
    xs.size.to_i64
  end
"#;
    let errs1 = check_str(src1).expect_err("Array.new must be rejected in no_alloc");
    assert!(errs1.iter().any(|e| e.message.contains("no_alloc")));

    let src2 = r#"
module NoAllocArrCap
  no_alloc

  def bad -> Int64
    xs = Array[Int64].with_capacity(16)
    xs.size.to_i64
  end
"#;
    let errs2 = check_str(src2).expect_err("Array.with_capacity must be rejected in no_alloc");
    assert!(errs2.iter().any(|e| e.message.contains("no_alloc")));
}

#[test]
fn no_alloc_78_rejects_string_new_and_push() {
    let src = r#"
module NoAllocString
  no_alloc

  def bad -> Int64
    mut sb = String.new
    sb.push!("hi")
    0
  end
"#;
    let errs = check_str(src).expect_err("String.new / push! must be rejected in no_alloc");
    assert!(errs.iter().any(|e| e.message.contains("no_alloc")));
}

#[test]
fn no_alloc_79_rejects_string_interpolation() {
    let src = r#"
module NoAllocInterp
  no_alloc

  def bad(x: Int64)
    puts "value=#{x}"
  end
"#;
    let errs = check_str(src).expect_err("string interpolation must be rejected in no_alloc");
    assert!(errs.iter().any(|e| e.message.contains("no_alloc")));
}

#[test]
fn no_alloc_80_rejects_string_concatenation() {
    let src = r#"
module NoAllocConcat
  no_alloc

  def bad(a: StrView, b: StrView) -> String
    a + b
  end
"#;
    let errs = check_str(src).expect_err("string concatenation must be rejected in no_alloc");
    assert!(errs.iter().any(|e| e.message.contains("no_alloc")));
}

#[test]
fn no_alloc_81_rejects_map_literal_and_map_new() {
    let src1 = r#"
module NoAllocMapLit
  no_alloc

  def bad -> Int64
    m = { "a" => 1 }
    0
  end
"#;
    let errs1 = check_str(src1).expect_err("map literal must be rejected in no_alloc");
    assert!(errs1.iter().any(|e| e.message.contains("no_alloc")));

    let src2 = r#"
module NoAllocMapNew
  no_alloc

  def bad -> Int64
    m = Map[String, Int64].new
    0
  end
"#;
    let errs2 = check_str(src2).expect_err("Map.new must be rejected in no_alloc");
    assert!(errs2.iter().any(|e| e.message.contains("no_alloc")));
}

#[test]
fn no_alloc_82_rejects_heap_allocating_std_builtins() {
    for (name, body) in [
        ("env_get", r#"_ = Env.get("PATH")"#),
        ("math_fmt", r#"_ = Math.fmt_f64(3.14, 2)"#),
        ("ffi_str", r#"_ = Ffi.string_from_ptr(Ffi.null, 4_u64)"#),
    ] {
        let src = format!(
            "module NoAllocBuiltin_{name}\n  no_alloc\n  def bad\n    {body}\n  end\n"
        );
        let errs = check_str(&src)
            .expect_err(&format!("{name} must be rejected in no_alloc"));
        assert!(
            errs.iter().any(|e| e.message.contains("no_alloc")),
            "{name} expected no_alloc error, got: {errs:?}"
        );
    }
}

#[test]
fn no_alloc_83_nested_module_enforces_boundary_while_outer_allows_alloc() {
    let bad = r#"
module OuterAllocAllowed
  def ok_outer -> Int64
    xs = [1, 2, 3]
    xs[0]
  end

  module InnerStrict
    no_alloc

    def bad_inner -> Int64
      ys = [4, 5, 6]
      ys[0]
    end
  end
"#;
    let errs = check_str(bad).expect_err("nested no_alloc module must reject heap allocation");
    assert!(errs.iter().any(|e| e.message.contains("no_alloc")));
}

#[test]
fn no_alloc_84_allows_fixed_array_structs_and_inline_atomics_runtime() {
    let dir = TestDir::new("no_alloc_positive");
    let src = r#"
module NoAllocPositive
  no_alloc

  #[repr(C)]
  struct Frame
    seq: UInt64
    payload: FixedArray[Int64, 8]
  end

  def sum_frame(f: Frame) -> Int64
    acc = 0
    i = 0
    while i < 8
      acc += f.payload[i]
      i += 1
    end
    acc
  end

  def main -> Int64
    buf: FixedArray[Int64, 8] = FixedArray.filled(0)
    i = 0
    while i < 8
      buf[i] = (i + 1) * 10
      i += 1
    end
    f = Frame.new(seq: 1_u64, payload: buf)
    counter: Int64 = 100
    p = Mem.addr_of(mut counter)
    prev = Atomic.fetch_add_i64(p, sum_frame(f))
    assert(prev == 100)
    assert(Atomic.load_i64(p) == 460)
    puts Atomic.load_i64(p)
    0
  end
"#;
    let built = build_native_with_dm(&dir, "no_alloc_pos", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "460");
}

#[test]
fn no_alloc_85_object_and_ir_have_zero_allocator_symbols() {
    let dir = TestDir::new("no_alloc_syms");
    let lib_src = r#"
module NoAllocZeroSyms
  no_alloc

  #[repr(C)]
  struct RingState
    head: UInt64
    tail: UInt64
    buf: FixedArray[UInt64, 16]
  end

  def ring_push_sum(mut r: RingState, val: UInt64) -> UInt64
    idx = (r.head & 15_u64).to_i64
    r.buf[idx] = val
    r.head = r.head + 1_u64
    r.buf[idx] + r.head
  end

  def atomic_bump(p: RawPtr) -> Int64
    Atomic.fetch_add_i64(p, 1)
  end
"#;
    let obj = build_library_object(
        &dir,
        "no_alloc_obj",
        lib_src,
        CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64),
    );
    let nm_out = run_tool("nm", &[obj.obj.to_str().unwrap()]);
    let readelf_syms = run_tool("readelf", &["-s", "-W", obj.obj.to_str().unwrap()]);

    for forbidden in [
        "malloc",
        "calloc",
        "realloc",
        "free",
        "dm_alloc",
        "dm_arr_new",
        "dm_string_concat",
    ] {
        assert!(
            !nm_out.contains(forbidden),
            "no_alloc object must NOT reference `{forbidden}` in nm:\n{nm_out}"
        );
        assert!(
            !readelf_syms.contains(forbidden),
            "no_alloc object must NOT reference `{forbidden}` in readelf -s:\n{readelf_syms}"
        );
        assert!(
            !obj.opt_ll.contains(&format!("@{forbidden}")),
            "no_alloc LLVM IR must NOT reference `@{forbidden}`:\n{}",
            obj.opt_ll
        );
    }
}

#[test]
fn no_alloc_86_linked_executable_user_code_has_zero_heap_calls() {
    let dir = TestDir::new("no_alloc_bin");
    let src = r#"
module NoAllocBin
  no_alloc

  def dot4(a: FixedArray[Int64, 4], b: FixedArray[Int64, 4]) -> Int64
    acc = 0
    i = 0
    while i < 4
      acc += a[i] * b[i]
      i += 1
    end
    acc
  end

  def main -> Int64
    a: FixedArray[Int64, 4] = FixedArray.filled(3)
    b: FixedArray[Int64, 4] = FixedArray.filled(7)
    puts dot4(a, b)
    0
  end
"#;
    let built = build_native_with_dm(&dir, "no_alloc_exe", src, &["-O2"]);
    assert_eq!(run_bin(&built.bin).trim(), "84");

    // Inspect user `main` disassembly and post-opt LLVM IR for zero malloc/calloc/realloc/free calls
    let d_main = disasm_symbol(&built.bin, "main");
    for forbidden in ["malloc", "calloc", "realloc", "free"] {
        assert!(
            !d_main.contains(forbidden),
            "no_alloc `main` disassembly must not call `{forbidden}`:\n{d_main}"
        );
        assert!(
            !built.opt_ll.contains(&format!("@{forbidden}(")),
            "no_alloc optimized LLVM IR must not call `@{forbidden}`:\n{}",
            built.opt_ll
        );
    }
}

#[test]
fn opt_87_smart_dead_stripping_eliminates_unused_rt_and_shrinks_binary() {
    let dir = TestDir::new("smart_gc_sections");
    let src = r#"
module MinimalBin

def main -> Int64
  puts "SMART_GC_OK"
  0
end
"#;
    let built = build_native_with_dm(&dir, "minimal_gc", src, &["-O3"]);
    assert_eq!(run_bin(&built.bin).trim(), "SMART_GC_OK");

    let size_bytes = std::fs::metadata(&built.bin)
        .expect("stat built binary")
        .len();
    assert!(
        size_bytes < 40_000,
        "minimal puts release binary should use no_std core runtime (< 40 KB), got {} bytes",
        size_bytes
    );

    let nm_out = std::process::Command::new("nm")
        .arg(&built.bin)
        .output()
        .expect("run nm");
    let syms = String::from_utf8_lossy(&nm_out.stdout);
    for forbidden in [
        "dm_gpu_launch_kernel",
        "dm_mock_scope_exit",
        "dm_proc_run",
        "dm_net_tcp_connect",
    ] {
        assert!(
            !syms.contains(forbidden),
            "minimal binary must not pull unused runtime symbol `{forbidden}`"
        );
    }
}

#[test]
fn opt_88_dwarf_debug_info_emits_source_lines_with_g_and_o0() {
    let dir = TestDir::new("dwarf_debug_info");
    let src = r#"module DwarfDemo

def add_twice(a: Int64, b: Int64) -> Int64
  x = a + b
  x + b
end

def main -> Int64
  res = add_twice(10, 16)
  puts "DWARF_OK:#{res}"
  0
end
"#;
    // 1. `-g -O2` emits DWARF IR metadata + preserves `.debug_line` in optimized binary
    let built = build_native_with_dm(&dir, "dwarf_demo", src, &["-O2", "-g"]);
    assert_eq!(run_bin(&built.bin).trim(), "DWARF_OK:42");
    assert!(
        built.opt_ll.contains("!DICompileUnit("),
        "expected !DICompileUnit in IR"
    );
    assert!(
        built.opt_ll.contains("!DISubprogram(name: \"main\""),
        "expected !DISubprogram for main in -O2 -g IR"
    );
    assert!(
        built.opt_ll.contains("!DILocation(line:"),
        "expected !DILocation in IR"
    );

    let readelf_out = std::process::Command::new("readelf")
        .args(["--debug-dump=decodedline"])
        .arg(&built.bin)
        .output()
        .expect("run readelf");
    assert!(readelf_out.status.success(), "readelf failed");
    let line_table = String::from_utf8_lossy(&readelf_out.stdout);
    assert!(
        line_table.contains("dwarf_demo.dm"),
        "DWARF decoded line table must reference `dwarf_demo.dm`, got:\n{}",
        &line_table[..line_table.len().min(1200)]
    );

    // 2. `-O0` emits DWARF by default (preserving non-inlined `add_twice`)
    let built_o0 = build_native_with_dm(&dir, "dwarf_demo_o0", src, &["-O0"]);
    assert_eq!(run_bin(&built_o0.bin).trim(), "DWARF_OK:42");
    assert!(
        built_o0.opt_ll.contains("!DISubprogram(name: \"add_twice\""),
        "expected !DISubprogram for add_twice in -O0 IR"
    );
    let readelf_o0 = std::process::Command::new("readelf")
        .args(["--debug-dump=decodedline"])
        .arg(&built_o0.bin)
        .output()
        .expect("run readelf -O0");
    let line_table_o0 = String::from_utf8_lossy(&readelf_o0.stdout);
    assert!(
        line_table_o0.contains("dwarf_demo_o0.dm"),
        "-O0 DWARF decoded line table must reference `dwarf_demo_o0.dm`"
    );
}

#[test]
fn opt_89_three_tier_runtime_minimizes_binary_size_at_o3_and_oz() {
    let dir = TestDir::new("three_tier_rt_size");

    // Tier 1 (RuntimeLinkMode::None): pure return 0 -> zero runtime linked
    let src_none = "module PureZero\ndef main -> Int64\n  0\nend\n";
    let b_none_o3 = build_native_with_dm(&dir, "pure_zero_o3", src_none, &["-O3"]);
    let b_none_oz = build_native_with_dm(&dir, "pure_zero_oz", src_none, &["-Oz"]);
    assert_eq!(run_bin(&b_none_o3.bin), "");
    assert_eq!(run_bin(&b_none_oz.bin), "");
    let sz_none_o3 = std::fs::metadata(&b_none_o3.bin).unwrap().len();
    let sz_none_oz = std::fs::metadata(&b_none_oz.bin).unwrap().len();
    assert!(
        sz_none_o3 < 16_384,
        "Tier-None -O3 binary should be < 16 KB, got {sz_none_o3} bytes"
    );
    assert!(
        sz_none_oz < 12_288,
        "Tier-None -Oz binary should be < 12 KB, got {sz_none_oz} bytes"
    );

    // Tier 2 (RuntimeLinkMode::CoreOnly): puts + String interpolation + Array + Str helpers
    let src_core = r#"module CoreOnlyDemo
def main -> Int64
  mut arr: Array[Int64] = []
  arr.push!(10)
  arr.push!(32)
  sum = arr[0] + arr[1]
  msg = "  hello #{sum}  "
  trimmed = msg.as_str.trim
  up = trimmed.upcase
  puts up
  0
end
"#;
    let b_core_o3 = build_native_with_dm(&dir, "core_only_o3", src_core, &["-O3"]);
    let b_core_oz = build_native_with_dm(&dir, "core_only_oz", src_core, &["-Oz"]);
    assert_eq!(run_bin(&b_core_o3.bin).trim(), "HELLO 42");
    assert_eq!(run_bin(&b_core_oz.bin).trim(), "HELLO 42");
    let sz_core_o3 = std::fs::metadata(&b_core_o3.bin).unwrap().len();
    let sz_core_oz = std::fs::metadata(&b_core_oz.bin).unwrap().len();
    assert!(
        sz_core_o3 < 40_960,
        "Tier-CoreOnly -O3 binary should be < 40 KB, got {sz_core_o3} bytes"
    );
    assert!(
        sz_core_oz < 32_768,
        "Tier-CoreOnly -Oz binary should be < 32 KB, got {sz_core_oz} bytes"
    );
}
