use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(name: &str) -> Self {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("dm_simd_arch_{pid}_{seq}_{name}"));
        std::fs::create_dir_all(&path).expect("create test scratch dir");
        Self { path }
    }

    fn file(&self, rel: &str) -> PathBuf {
        self.path.join(rel)
    }

    fn write_dm(&self, filename: &str, src: &str) -> PathBuf {
        let p = self.file(filename);
        std::fs::write(&p, src).expect("write .dm source");
        p
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn run_tool_stdout(tool: &str, args: &[&str]) -> String {
    let out = Command::new(tool)
        .env("LC_ALL", "C")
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

fn readelf_header(path: &Path) -> String {
    run_tool_stdout("readelf", &["-h", path.to_str().unwrap()])
}

fn readelf_symbols(path: &Path) -> String {
    run_tool_stdout("readelf", &["-sW", path.to_str().unwrap()])
}

fn nm_symbols(path: &Path) -> String {
    run_tool_stdout("nm", &[path.to_str().unwrap()])
}

fn objdump_disasm(path: &Path) -> String {
    run_tool_stdout(
        "llvm-objdump",
        &["-d", "--no-show-raw-insn", path.to_str().unwrap()],
    )
}

fn run_dm(test_name: &str, src: &str, extra_args: &[&str]) -> String {
    let dir = TestDir::new(test_name);
    let dm_path = dir.write_dm("prog.dm", src);
    let mut cmd = Command::new(dm_bin());
    cmd.current_dir(repo_root()).arg("run");
    cmd.args(extra_args);
    cmd.arg(&dm_path);
    let out = cmd.output().expect("run dm run");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        out.status.success(),
        "[{test_name}] `dm run` failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    stdout
}

struct X86BuildArtifacts {
    ir_opt: String,
    ir_unopt: String,
    obj_readelf_h: String,
    obj_nm: String,
    obj_readelf_s: String,
    obj_disasm: String,
    bin_readelf_h: Option<String>,
    bin_stdout: Option<String>,
}

/// Builds a Demantoid program for x86_64.
/// - If `has_main` is true: links native x86_64 binary, runs it, AND compiles the optimized IR to an
///   unlinked x86_64 `.o` via `llc -filetype=obj`.
/// - If `has_main` is false: uses `--emit-asm` (skipping host link) so all `pub def` symbols stay
///   external (non-inlined, non-constant-folded) and compiles optimized IR to `.o`.
fn build_x86_64(
    test_name: &str,
    src: &str,
    has_main: bool,
    extra_build_flags: &[&str],
    llc_extra: &[&str],
) -> X86BuildArtifacts {
    let dir = TestDir::new(test_name);
    let dm_path = dir.write_dm("prog.dm", src);
    let ll_opt = dir.file("out.opt.ll");
    let ll_unopt = dir.file("out.unopt.ll");
    let asm_path = dir.file("out.s");
    let obj_path = dir.file("out.o");
    let bin_path = dir.file("out_bin");

    let mut cmd = Command::new(dm_bin());
    cmd.current_dir(repo_root())
        .arg("build")
        .arg("--target")
        .arg("x86_64")
        .arg("--emit-llvm")
        .arg(&ll_opt)
        .arg("--emit-llvm-unopt")
        .arg(&ll_unopt)
        .arg("--emit-asm")
        .arg(&asm_path);
    if has_main {
        cmd.arg("-o").arg(&bin_path);
    }
    cmd.args(extra_build_flags);
    cmd.arg(&dm_path);

    let out = cmd.output().expect("run dm build x86_64");
    assert!(
        out.status.success(),
        "[{test_name}] `dm build --target x86_64` failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let mut llc_args: Vec<&str> = vec![
        "-mtriple=x86_64-pc-linux-gnu",
        "-filetype=obj",
        "-relocation-model=pic",
    ];
    let has_opt_flag = llc_extra.iter().any(|a| a.starts_with("-O"));
    if !has_opt_flag {
        llc_args.push("-O2");
    }
    llc_args.extend_from_slice(llc_extra);
    llc_args.push(ll_opt.to_str().unwrap());
    llc_args.push("-o");
    llc_args.push(obj_path.to_str().unwrap());
    let _ = run_tool_stdout("llc", &llc_args);

    let ir_opt = std::fs::read_to_string(&ll_opt).expect("read opt IR");
    let ir_unopt = std::fs::read_to_string(&ll_unopt).expect("read unopt IR");
    let obj_readelf_h = readelf_header(&obj_path);
    let obj_nm = nm_symbols(&obj_path);
    let obj_readelf_s = readelf_symbols(&obj_path);
    let obj_disasm = objdump_disasm(&obj_path);

    let (bin_readelf_h, bin_stdout) = if has_main {
        let bh = readelf_header(&bin_path);
        let run = Command::new(&bin_path).output().expect("run compiled binary");
        let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
        assert!(
            run.status.success(),
            "[{test_name}] compiled x86_64 binary failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        (Some(bh), Some(stdout))
    } else {
        (None, None)
    };

    X86BuildArtifacts {
        ir_opt,
        ir_unopt,
        obj_readelf_h,
        obj_nm,
        obj_readelf_s,
        obj_disasm,
        bin_readelf_h,
        bin_stdout,
    }
}

struct Arm64BuildArtifacts {
    ir_opt: String,
    ir_unopt: String,
    readelf_h: String,
    nm: String,
    readelf_s: String,
    disasm: String,
}

fn build_arm64(test_name: &str, src: &str, extra_build_flags: &[&str]) -> Arm64BuildArtifacts {
    let dir = TestDir::new(test_name);
    let dm_path = dir.write_dm("prog.dm", src);
    let ll_opt = dir.file("out.opt.ll");
    let ll_unopt = dir.file("out.unopt.ll");
    let obj_path = dir.file("out.o");

    let mut cmd = Command::new(dm_bin());
    cmd.current_dir(repo_root())
        .arg("build")
        .arg("--target")
        .arg("arm64")
        .arg("--emit-llvm")
        .arg(&ll_opt)
        .arg("--emit-llvm-unopt")
        .arg(&ll_unopt)
        .arg("-o")
        .arg(&obj_path);
    cmd.args(extra_build_flags);
    cmd.arg(&dm_path);

    let out = cmd.output().expect("run dm build arm64");
    assert!(
        out.status.success(),
        "[{test_name}] `dm build --target arm64` failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let ir_opt = std::fs::read_to_string(&ll_opt).expect("read arm64 opt IR");
    let ir_unopt = std::fs::read_to_string(&ll_unopt).expect("read arm64 unopt IR");
    let readelf_h = readelf_header(&obj_path);
    let nm = nm_symbols(&obj_path);
    let readelf_s = readelf_symbols(&obj_path);
    let disasm = objdump_disasm(&obj_path);

    Arm64BuildArtifacts {
        ir_opt,
        ir_unopt,
        readelf_h,
        nm,
        readelf_s,
        disasm,
    }
}

fn assert_contains_any(haystack: &str, needles: &[&str], ctx: &str) {
    let lower = haystack.to_ascii_lowercase();
    assert!(
        needles.iter().any(|n| lower.contains(&n.to_ascii_lowercase())),
        "{ctx}: expected one of {needles:?}, not found.\nSnippet:\n{}",
        haystack.lines().take(120).collect::<Vec<_>>().join("\n")
    );
}

fn assert_no_heap_symbols(nm_out: &str, readelf_s_out: &str, ctx: &str) {
    let forbidden = [
        "malloc",
        "calloc",
        "realloc",
        "free",
        "dm_alloc",
        "dm_realloc",
        "dm_free",
    ];
    for sym in forbidden {
        for line in nm_out.lines() {
            let name = line.split_whitespace().last().unwrap_or("");
            assert!(
                name != sym && !name.starts_with(&format!("{sym}@")),
                "{ctx}: unexpected heap symbol `{sym}` in `nm` output:\n{nm_out}"
            );
        }
        for line in readelf_s_out.lines() {
            let name = line.split_whitespace().last().unwrap_or("");
            assert!(
                name != sym && !name.starts_with(&format!("{sym}@")),
                "{ctx}: unexpected heap symbol `{sym}` in `readelf -s` output:\n{readelf_s_out}"
            );
        }
    }
}

/// Extract disassembly lines belonging to a specific symbol name (substring match on `<...name...>:`).
fn disasm_function_body(disasm: &str, sym_substr: &str) -> String {
    let mut collecting = false;
    let mut out = String::new();
    for line in disasm.lines() {
        if line.ends_with(">:") && line.contains('<') {
            if collecting {
                break;
            }
            if line.contains(sym_substr) {
                collecting = true;
                out.push_str(line);
                out.push('\n');
            }
        } else if collecting {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

// ============================================================================
// PILLAR 1: Native `Vec[T, N]` & Typed SIMD Vectors (Tests 1..=28)
// ============================================================================

#[test]
fn simd_01_u8x16_splat_zero_len_and_lane_extract() {
    let lib = r#"
module SimdU8x16Basic
no_alloc

pub def splat_and_get(x: UInt8, idx: Int64) -> UInt8
  v = u8x16.splat(x)
  v.get(idx)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  z = u8x16.zero
  assert z.len == 16_u64
  assert z.lanes == 16_u64
  assert z[0] == 0_u8 && z[15] == 0_u8

  v = u8x16.splat(42_u8)
  assert v[0] == 42_u8 && v[7] == 42_u8 && v[15] == 42_u8
  assert v.get(3) == 42_u8
  # Power-of-two lane wrap safety: index 19 wraps to lane 3
  assert v[19] == 42_u8
  assert splat_and_get(99_u8, 5) == 99_u8
  puts "U8X16_BASIC_OK"
  0
end
"#
    );
    let out = run_dm("simd_01_run", &main_src, &[]);
    assert_eq!(out.trim(), "U8X16_BASIC_OK");

    let art = build_x86_64("simd_01_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("<16 x i8>"));
    assert!(art.ir_unopt.contains("shufflevector <16 x i8>"));
    assert!(art.ir_unopt.contains("extractelement <16 x i8>"));
    let body = disasm_function_body(&art.obj_disasm, "splat_and_get");
    assert!(!body.is_empty(), "expected splat_and_get in x86_64 disasm");
}

#[test]
fn simd_02_u8x16_from_array_to_array_and_elementwise_ops() {
    let lib = r#"
module SimdU8x16Arith
no_alloc

pub def vec_u8x16_add_xor(a: u8x16, b: u8x16) -> u8x16
  (a + b) ^ u8x16.splat(0x0F_u8)
end

pub def vec_u8x16_sub_and_or(a: u8x16, b: u8x16) -> u8x16
  ((a - b) & u8x16.splat(0xFE_u8)) | u8x16.splat(1_u8)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  bb: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  i: Size = 0_u64
  while i < 16_u64
    aa[i] = (i * 10_u64).to_u8
    bb[i] = (i + 1_u64).to_u8
    i += 1_u64
  end
  va = u8x16.from_array(aa)
  vb = u8x16.from_array(bb)

  sum = va + vb
  assert sum[0] == 1_u8 && sum[5] == 56_u8 && sum[15] == 166_u8

  # Scalar broadcast
  inc = va + 3_u8
  assert inc[0] == 3_u8 && inc[2] == 23_u8

  diff = (va + 20_u8) - vb
  assert diff[0] == 19_u8 && diff[4] == 55_u8

  prod = vb * u8x16.splat(2_u8)
  assert prod[0] == 2_u8 && prod[7] == 16_u8

  xr = vec_u8x16_add_xor(va, vb)
  assert xr[0] == (1_u8 ^ 0x0F_u8)
  assert xr[3] == (34_u8 ^ 0x0F_u8)

  bitr = vec_u8x16_sub_and_or(va + 20_u8, vb)
  assert((bitr[0] & 1_u8) == 1_u8)

  shl_v = vb << u8x16.splat(1_u8)
  shr_v = shl_v >> u8x16.splat(1_u8)
  assert shr_v[6] == 7_u8

  arr_out = sum.to_array
  assert arr_out[10] == 111_u8
  puts "U8X16_ARITH_OK"
  0
end
"#
    );
    let out = run_dm("simd_02_run", &main_src, &[]);
    assert_eq!(out.trim(), "U8X16_ARITH_OK");

    let art = build_x86_64("simd_02_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("add <16 x i8>"));
    assert!(art.ir_unopt.contains("sub <16 x i8>"));
    assert!(art.ir_unopt.contains("xor <16 x i8>"));
    let body = disasm_function_body(&art.obj_disasm, "vec_u8x16_add_xor");
    assert_contains_any(&body, &["paddb", "vpaddb"], "u8x16 add in x86_64 disasm");
    assert_contains_any(&body, &["pxor", "vpxor", "xorps"], "u8x16 xor in x86_64 disasm");
}

#[test]
fn simd_03_i8x16_signed_arithmetic_shifts_and_comparisons() {
    let lib = r#"
module SimdI8x16Signed
no_alloc

pub def i8x16_neg_cmp_mask(a: i8x16, b: i8x16) -> UInt64
  (a < b).bitmask
end

pub def i8x16_ashr_minmax(a: i8x16, b: i8x16) -> i8x16
  (a >> i8x16.splat(2_i8)).min(b).max(i8x16.splat(-100_i8))
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[Int8, 16] = FixedArray.filled(0_i8)
  bb: FixedArray[Int8, 16] = FixedArray.filled(0_i8)
  aa[0] = -16_i8
  aa[1] = -4_i8
  aa[2] = 10_i8
  aa[3] = 20_i8
  bb[0] = -8_i8
  bb[1] = -4_i8
  bb[2] = 5_i8
  bb[3] = 25_i8
  va = i8x16.from_array(aa)
  vb = i8x16.from_array(bb)

  # Signed arithmetic right shift preserves sign
  ash = va >> i8x16.splat(2_i8)
  assert ash[0] == -4_i8
  assert ash[1] == -1_i8
  assert ash[2] == 2_i8

  # Signed comparisons
  lt_m = i8x16_neg_cmp_mask(va, vb)
  assert lt_m == ((1_u64 << 0_u64) | (1_u64 << 3_u64))

  gt_m = (va > vb).bitmask
  assert gt_m == (1_u64 << 2_u64)

  eq_m = (va == vb).bitmask
  assert((eq_m & (1_u64 << 1_u64)) != 0_u64)

  mn = va.min(vb)
  mx = va.max(vb)
  assert mn[0] == -16_i8 && mx[0] == -8_i8
  assert mn[2] == 5_i8 && mx[2] == 10_i8
  assert i8x16_ashr_minmax(va, vb)[0] == -8_i8
  puts "I8X16_SIGNED_OK"
  0
end
"#
    );
    let out = run_dm("simd_03_run", &main_src, &[]);
    assert_eq!(out.trim(), "I8X16_SIGNED_OK");

    let art = build_x86_64("simd_03_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("ashr <16 x i8>"));
    assert!(art.ir_unopt.contains("icmp slt <16 x i8>"));
    assert!(art.ir_unopt.contains("@llvm.smin.v16i8"));
    assert!(art.ir_unopt.contains("@llvm.smax.v16i8"));
    let body = disasm_function_body(&art.obj_disasm, "i8x16_neg_cmp_mask");
    assert_contains_any(&body, &["pcmpgtb", "vpcmpgtb"], "i8x16 signed cmp");
    assert_contains_any(&body, &["pmovmskb", "vpmovmskb"], "i8x16 bitmask");
}

#[test]
fn simd_04_generic_vec_u16x8_arithmetic_and_ir() {
    let lib = r#"
module SimdVecU16x8
no_alloc

pub def u16x8_add_mul(a: Vec[UInt16, 8], b: Vec[UInt16, 8]) -> Vec[UInt16, 8]
  (a + b) * Vec[UInt16, 8].splat(3_u16)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[UInt16, 8] = FixedArray.filled(0_u16)
  bb: FixedArray[UInt16, 8] = FixedArray.filled(0_u16)
  i: Size = 0_u64
  while i < 8_u64
    aa[i] = ((i + 1_u64) * 100_u64).to_u16
    bb[i] = (i * 50_u64).to_u16
    i += 1_u64
  end
  va: Vec[UInt16, 8] = Vec[UInt16, 8].from_array(aa)
  vb: Vec[UInt16, 8] = Vec[UInt16, 8].from_array(bb)

  r = u16x8_add_mul(va, vb)
  assert r[0] == 300_u16
  assert r[1] == 750_u16
  assert r[7] == 3450_u16

  z: Vec[UInt16, 8] = Vec[UInt16, 8].zero
  assert z[0] == 0_u16 && z[7] == 0_u16

  divv = r / Vec[UInt16, 8].splat(10_u16)
  assert divv[0] == 30_u16 && divv[7] == 345_u16

  assert va.min(vb)[0] == 0_u16
  assert va.max(vb)[7] == 800_u16
  assert va.sum == 3600_u16
  puts "VEC_U16X8_OK"
  0
end
"#
    );
    let out = run_dm("simd_04_run", &main_src, &[]);
    assert_eq!(out.trim(), "VEC_U16X8_OK");

    let art = build_x86_64("simd_04_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("<8 x i16>"));
    assert!(art.ir_unopt.contains("add <8 x i16>"));
    assert!(art.ir_unopt.contains("mul <8 x i16>"));
    let body = disasm_function_body(&art.obj_disasm, "u16x8_add_mul");
    assert_contains_any(&body, &["paddw", "vpaddw"], "u16x8 paddw");
    assert_contains_any(
        &body,
        &["pmullw", "vpmullw", "psllw", "vpsllw", "paddw"],
        "u16x8 mul by 3",
    );
}

#[test]
fn simd_05_generic_vec_i16x8_signed_and_saturating() {
    let lib = r#"
module SimdVecI16x8
no_alloc

pub def i16x8_sat_add(a: Vec[Int16, 8], b: Vec[Int16, 8]) -> Vec[Int16, 8]
  saturating do
    a + b
  end
end

pub def i16x8_sat_sub(a: Vec[Int16, 8], b: Vec[Int16, 8]) -> Vec[Int16, 8]
  saturating do
    a - b
  end
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  hi = Vec[Int16, 8].splat(30000_i16)
  add_r = i16x8_sat_add(hi, Vec[Int16, 8].splat(10000_i16))
  assert add_r[0] == 32767_i16 && add_r[7] == 32767_i16

  lo = Vec[Int16, 8].splat(-30000_i16)
  sub_r = i16x8_sat_sub(lo, Vec[Int16, 8].splat(10000_i16))
  assert sub_r[0] == -32768_i16 && sub_r[7] == -32768_i16

  mid = i16x8_sat_add(Vec[Int16, 8].splat(100_i16), Vec[Int16, 8].splat(-40_i16))
  assert mid[3] == 60_i16
  puts "VEC_I16X8_SAT_OK"
  0
end
"#
    );
    let out = run_dm("simd_05_run", &main_src, &[]);
    assert_eq!(out.trim(), "VEC_I16X8_SAT_OK");

    let art = build_x86_64("simd_05_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("@llvm.sadd.sat.v8i16"));
    assert!(art.ir_unopt.contains("@llvm.ssub.sat.v8i16"));
    let add_body = disasm_function_body(&art.obj_disasm, "i16x8_sat_add");
    let sub_body = disasm_function_body(&art.obj_disasm, "i16x8_sat_sub");
    assert_contains_any(&add_body, &["paddsw", "vpaddsw"], "i16x8 paddsw");
    assert_contains_any(&sub_body, &["psubsw", "vpsubsw"], "i16x8 psubsw");
}

#[test]
fn simd_06_u32x4_arithmetic_bitwise_and_reductions() {
    let lib = r#"
module SimdU32x4
no_alloc

pub def u32x4_mul_add(a: u32x4, b: u32x4) -> u32x4
  (a * b) + u32x4.splat(5_u32)
end

pub def u32x4_div_sum(a: u32x4, b: u32x4) -> UInt32
  (a / b).sum
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[UInt32, 4] = FixedArray.filled(0_u32)
  bb: FixedArray[UInt32, 4] = FixedArray.filled(0_u32)
  aa[0] = 10_u32; aa[1] = 20_u32; aa[2] = 30_u32; aa[3] = 40_u32
  bb[0] = 2_u32;  bb[1] = 3_u32;  bb[2] = 4_u32;  bb[3] = 5_u32
  va = u32x4.from_array(aa)
  vb = u32x4.from_array(bb)

  r = u32x4_mul_add(va, vb)
  assert r[0] == 25_u32 && r[1] == 65_u32 && r[2] == 125_u32 && r[3] == 205_u32
  assert r.sum == 420_u32
  assert va.dot(vb) == 400_u32
  assert u32x4_div_sum(va, vb) == (5_u32 + 6_u32 + 7_u32 + 8_u32)
  assert((va % vb)[1] == 2_u32)
  assert((va & vb)[0] == 2_u32)
  assert((va | vb)[0] == 10_u32)
  assert((va ^ vb)[0] == 8_u32)
  assert va.min(vb)[3] == 5_u32
  assert va.max(vb)[3] == 40_u32
  puts "U32X4_OK"
  0
end
"#
    );
    let out = run_dm("simd_06_run", &main_src, &[]);
    assert_eq!(out.trim(), "U32X4_OK");

    let art = build_x86_64("simd_06_obj", lib, false, &["--lto", "none"], &["-mattr=+sse4.1"]);
    assert!(art.ir_unopt.contains("<4 x i32>"));
    assert!(art.ir_unopt.contains("udiv <4 x i32>"));
    assert!(art.ir_unopt.contains("@llvm.vector.reduce.add.v4i32"));
    let body = disasm_function_body(&art.obj_disasm, "u32x4_mul_add");
    assert_contains_any(&body, &["pmulld", "vpmulld"], "u32x4 pmulld");
    assert_contains_any(&body, &["paddd", "vpaddd"], "u32x4 paddd");
}

#[test]
fn simd_07_i32x4_signed_arithmetic_min_max_and_hsum() {
    let lib = r#"
module SimdI32x4
no_alloc

pub def i32x4_kernel(a: i32x4, b: i32x4, c: i32x4) -> Int32
  (a.min(b) + b.max(c)).hsum
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[Int32, 4] = FixedArray.filled(0_i32)
  bb: FixedArray[Int32, 4] = FixedArray.filled(0_i32)
  aa[0] = -10_i32; aa[1] = 20_i32; aa[2] = -30_i32; aa[3] = 40_i32
  bb[0] = 5_i32;   bb[1] = -5_i32; bb[2] = 10_i32;  bb[3] = -20_i32
  va = i32x4.from_array(aa)
  vb = i32x4.from_array(bb)

  assert i32x4_kernel(va, vb, va) == 10_i32
  assert((va - vb)[0] == -15_i32)
  assert((va / vb)[0] == -2_i32)
  assert va.dot(vb) == (-50_i32 - 100_i32 - 300_i32 - 800_i32)
  puts "I32X4_OK"
  0
end
"#
    );
    let out = run_dm("simd_07_run", &main_src, &[]);
    assert_eq!(out.trim(), "I32X4_OK");

    let art = build_x86_64("simd_07_obj", lib, false, &["--lto", "none"], &["-mattr=+sse4.1"]);
    assert!(art.ir_unopt.contains("@llvm.smin.v4i32"));
    assert!(art.ir_unopt.contains("@llvm.smax.v4i32"));
    assert!(art.ir_unopt.contains("@llvm.vector.reduce.add.v4i32"));
    let body = disasm_function_body(&art.obj_disasm, "i32x4_kernel");
    assert_contains_any(&body, &["pminsd", "vpminsd"], "i32x4 pminsd");
    assert_contains_any(&body, &["pmaxsd", "vpmaxsd"], "i32x4 pmaxsd");
    assert_contains_any(&body, &["paddd", "vpaddd"], "i32x4 paddd");
}

#[test]
fn simd_08_u64x2_and_i64x2_arithmetic_and_bitwise() {
    let lib = r#"
module Simd64x2
no_alloc

pub def u64x2_add_sub(a: u64x2, b: u64x2) -> u64x2
  (a + b) - u64x2.splat(10_u64)
end

pub def i64x2_add_signed(a: Vec[Int64, 2], b: Vec[Int64, 2]) -> Vec[Int64, 2]
  a + b
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[UInt64, 2] = FixedArray.filled(0_u64)
  bb: FixedArray[UInt64, 2] = FixedArray.filled(0_u64)
  aa[0] = 1_000_000_000_000_u64
  aa[1] = 2_000_000_000_000_u64
  bb[0] = 500_u64
  bb[1] = 700_u64
  va = u64x2.from_array(aa)
  vb = u64x2.from_array(bb)

  r = u64x2_add_sub(va, vb)
  assert r[0] == 1_000_000_000_490_u64
  assert r[1] == 2_000_000_000_690_u64
  assert r.sum == 3_000_000_001_180_u64
  assert((va ^ vb)[0] == (1_000_000_000_000_u64 ^ 500_u64))
  gt_m = (va > vb).bitmask
  assert gt_m == 3_u64

  sa: FixedArray[Int64, 2] = FixedArray.filled(0)
  sb: FixedArray[Int64, 2] = FixedArray.filled(0)
  sa[0] = -100; sa[1] = 250
  sb[0] = 40;   sb[1] = -300
  sr = i64x2_add_signed(Vec[Int64, 2].from_array(sa), Vec[Int64, 2].from_array(sb))
  assert sr[0] == -60 && sr[1] == -50
  puts "U64X2_I64X2_OK"
  0
end
"#
    );
    let out = run_dm("simd_08_run", &main_src, &[]);
    assert_eq!(out.trim(), "U64X2_I64X2_OK");

    let art = build_x86_64("simd_08_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("<2 x i64>"));
    assert!(art.ir_unopt.contains("add <2 x i64>"));
    assert!(art.ir_unopt.contains("sub <2 x i64>"));
    let body = disasm_function_body(&art.obj_disasm, "u64x2_add_sub");
    assert_contains_any(&body, &["paddq", "vpaddq"], "u64x2 paddq");
}

#[test]
fn simd_09_f32x4_arithmetic_fma_min_max_dot_sum() {
    let lib = r#"
module SimdF32x4
no_alloc

pub def f32x4_saxpy(a: f32x4, x: f32x4, y: f32x4) -> f32x4
  a.fma(x, y)
end

pub def f32x4_div_add(a: f32x4, b: f32x4) -> f32x4
  (a + b) / f32x4.splat(2.0_f32)
end

pub def f32x4_hsum(a: f32x4) -> Float32
  a.sum
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[Float32, 4] = FixedArray.filled(0.0_f32)
  bb: FixedArray[Float32, 4] = FixedArray.filled(0.0_f32)
  aa[0] = 1.0_f32; aa[1] = 2.0_f32; aa[2] = 3.0_f32; aa[3] = 4.0_f32
  bb[0] = 5.0_f32; bb[1] = 6.0_f32; bb[2] = 7.0_f32; bb[3] = 8.0_f32
  va = f32x4.from_array(aa)
  vb = f32x4.from_array(bb)

  avg = f32x4_div_add(va, vb)
  assert avg[0] == 3.0_f32 && avg[1] == 4.0_f32 && avg[2] == 5.0_f32 && avg[3] == 6.0_f32

  fma_r = f32x4_saxpy(va, vb, f32x4.splat(1.0_f32))
  assert fma_r[0] == 6.0_f32 && fma_r[3] == 33.0_f32
  assert va.dot(vb) == 70.0_f32
  assert f32x4_hsum(va) == 10.0_f32
  assert va.min(vb)[0] == 1.0_f32 && va.max(vb)[3] == 8.0_f32
  assert((vb - va)[2] == 4.0_f32)
  puts "F32X4_OK"
  0
end
"#
    );
    let out = run_dm("simd_09_run", &main_src, &[]);
    assert_eq!(out.trim(), "F32X4_OK");

    let art = build_x86_64("simd_09_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("<4 x float>"));
    assert!(art.ir_unopt.contains("@llvm.fma.v4f32"));
    assert!(art.ir_unopt.contains("@llvm.vector.reduce.fadd.v4f32"));
    let body = disasm_function_body(&art.obj_disasm, "f32x4_div_add");
    assert_contains_any(&body, &["addps", "vaddps"], "f32x4 addps");
    assert_contains_any(&body, &["mulps", "vmulps", "divps", "vdivps"], "f32x4 mulps/divps");
}

#[test]
fn simd_10_f64x2_arithmetic_fma_min_max_and_comparisons() {
    let lib = r#"
module SimdF64x2
no_alloc

pub def f64x2_mul_add(a: f64x2, b: f64x2) -> f64x2
  (a * b) + f64x2.splat(1.5)
end

pub def f64x2_gt_mask(a: f64x2, b: f64x2) -> UInt64
  (a > b).bitmask
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[Float64, 2] = FixedArray.filled(0.0)
  bb: FixedArray[Float64, 2] = FixedArray.filled(0.0)
  aa[0] = 3.0; aa[1] = -4.0
  bb[0] = 2.0; bb[1] = 5.0
  va = f64x2.from_array(aa)
  vb = f64x2.from_array(bb)

  r = f64x2_mul_add(va, vb)
  assert r[0] == 7.5 && r[1] == -18.5
  assert va.fma(vb, f64x2.splat(10.0))[0] == 16.0
  assert va.min(vb)[0] == 2.0 && va.min(vb)[1] == -4.0
  assert va.max(vb)[0] == 3.0 && va.max(vb)[1] == 5.0
  assert va.dot(vb) == -14.0
  assert vb.sum == 7.0
  assert f64x2_gt_mask(va, vb) == 1_u64
  lt_m = (va < vb).bitmask
  assert lt_m == 2_u64
  puts "F64X2_OK"
  0
end
"#
    );
    let out = run_dm("simd_10_run", &main_src, &[]);
    assert_eq!(out.trim(), "F64X2_OK");

    let art = build_x86_64("simd_10_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("<2 x double>"));
    assert!(art.ir_unopt.contains("fcmp "));
    let body = disasm_function_body(&art.obj_disasm, "f64x2_mul_add");
    assert_contains_any(&body, &["mulpd", "vmulpd"], "f64x2 mulpd");
    assert_contains_any(&body, &["addpd", "vaddpd"], "f64x2 addpd");
}

#[test]
fn simd_11_256bit_u8x32_avx2_execution_ir_and_disasm() {
    let lib = r#"
module SimdU8x32Avx2
no_alloc

pub def u8x32_add_and_mask(a: u8x32, b: u8x32, target: UInt8) -> UInt64
  s = saturating do
    a + b
  end
  (s == target).bitmask
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[UInt8, 32] = FixedArray.filled(10_u8)
  bb: FixedArray[UInt8, 32] = FixedArray.filled(20_u8)
  aa[0] = 250_u8; bb[0] = 50_u8
  aa[31] = 200_u8; bb[31] = 100_u8
  va = u8x32.from_array(aa)
  vb = u8x32.from_array(bb)

  m = u8x32_add_and_mask(va, vb, 255_u8)
  assert m == ((1_u64 << 0_u64) | (1_u64 << 31_u64))

  xorv = va ^ vb
  assert xorv[5] == (10_u8 ^ 20_u8)
  assert va.len == 32_u64
  puts "U8X32_AVX2_OK"
  0
end
"#
    );
    let out = run_dm("simd_11_run", &main_src, &["--features", "+avx2"]);
    assert_eq!(out.trim(), "U8X32_AVX2_OK");

    let art = build_x86_64(
        "simd_11_obj",
        lib,
        false,
        &["--lto", "none", "--features", "+avx2"],
        &["-mattr=+avx2"],
    );
    assert!(art.ir_unopt.contains("<32 x i8>"));
    assert!(art.ir_unopt.contains("@llvm.uadd.sat.v32i8"));
    let body = disasm_function_body(&art.obj_disasm, "u8x32_add_and_mask");
    assert_contains_any(&body, &["vpaddusb"], "AVX2 vpaddusb");
    assert_contains_any(&body, &["vpmovmskb"], "AVX2 vpmovmskb");
}

#[test]
fn simd_12_256bit_i32x8_avx2_execution_ir_and_disasm() {
    let lib = r#"
module SimdI32x8Avx2
no_alloc

pub def i32x8_mul_add(a: i32x8, b: i32x8, c: i32x8) -> i32x8
  (a * b) + c
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[Int32, 8] = FixedArray.filled(0_i32)
  bb: FixedArray[Int32, 8] = FixedArray.filled(0_i32)
  i: Size = 0_u64
  while i < 8_u64
    aa[i] = (i.to_i64 - 3).to_i32
    bb[i] = 4_i32
    i += 1_u64
  end
  va = i32x8.from_array(aa)
  vb = i32x8.from_array(bb)
  r = i32x8_mul_add(va, vb, i32x8.splat(1_i32))
  assert r[0] == -11_i32 && r[3] == 1_i32 && r[7] == 17_i32
  assert r.sum == 24_i32
  assert va.min(vb)[0] == -3_i32 && va.max(vb)[7] == 4_i32
  puts "I32X8_AVX2_OK"
  0
end
"#
    );
    let out = run_dm("simd_12_run", &main_src, &["--features", "+avx2"]);
    assert_eq!(out.trim(), "I32X8_AVX2_OK");

    let art = build_x86_64(
        "simd_12_obj",
        lib,
        false,
        &["--lto", "none", "--features", "+avx2"],
        &["-mattr=+avx2"],
    );
    assert!(art.ir_unopt.contains("<8 x i32>"));
    let body = disasm_function_body(&art.obj_disasm, "i32x8_mul_add");
    assert_contains_any(&body, &["vpmulld"], "AVX2 vpmulld");
    assert_contains_any(&body, &["vpaddd"], "AVX2 vpaddd");
}

#[test]
fn simd_13_256bit_f32x8_avx2_fma_and_dot() {
    let lib = r#"
module SimdF32x8Avx2
no_alloc

pub def f32x8_fma_kernel(a: f32x8, b: f32x8, c: f32x8) -> f32x8
  a.fma(b, c)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[Float32, 8] = FixedArray.filled(2.0_f32)
  bb: FixedArray[Float32, 8] = FixedArray.filled(3.0_f32)
  cc: FixedArray[Float32, 8] = FixedArray.filled(0.5_f32)
  aa[7] = 10.0_f32
  va = f32x8.from_array(aa)
  vb = f32x8.from_array(bb)
  vc = f32x8.from_array(cc)

  r = f32x8_fma_kernel(va, vb, vc)
  assert r[0] == 6.5_f32 && r[7] == 30.5_f32
  assert r.sum == 76.0_f32
  assert va.dot(vb) == 72.0_f32
  puts "F32X8_AVX2_FMA_OK"
  0
end
"#
    );
    let out = run_dm("simd_13_run", &main_src, &["--features", "+avx2,+fma"]);
    assert_eq!(out.trim(), "F32X8_AVX2_FMA_OK");

    let art = build_x86_64(
        "simd_13_obj",
        lib,
        false,
        &["--lto", "none", "--features", "+avx2,+fma"],
        &["-mattr=+avx2,+fma"],
    );
    assert!(art.ir_unopt.contains("<8 x float>"));
    assert!(art.ir_unopt.contains("@llvm.fma.v8f32"));
    let body = disasm_function_body(&art.obj_disasm, "f32x8_fma_kernel");
    assert_contains_any(&body, &["vfmadd"], "AVX2/FMA vfmadd*ps");
}

#[test]
fn simd_14_256bit_f64x4_and_u64x4_avx2() {
    let lib = r#"
module Simd256F64U64
no_alloc

pub def f64x4_add_mul(a: f64x4, b: f64x4) -> f64x4
  (a + b) * f64x4.splat(0.5)
end

pub def u64x4_add_vec(a: u64x4, b: u64x4) -> u64x4
  a + b
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  fa = f64x4.splat(3.0)
  fb = f64x4.splat(5.0)
  fr = f64x4_add_mul(fa, fb)
  assert fr[0] == 4.0 && fr[3] == 4.0 && fr.sum == 16.0
  assert fa.fma(fb, f64x4.splat(1.0)).sum == 64.0

  ua = u64x4.splat(100_u64)
  ub = u64x4.splat(25_u64)
  ur = u64x4_add_vec(ua, ub)
  assert ur[0] == 125_u64 && ur[3] == 125_u64 && ur.sum == 500_u64
  puts "F64X4_U64X4_OK"
  0
end
"#
    );
    let out = run_dm("simd_14_run", &main_src, &["--features", "+avx2"]);
    assert_eq!(out.trim(), "F64X4_U64X4_OK");

    let art = build_x86_64(
        "simd_14_obj",
        lib,
        false,
        &["--lto", "none", "--features", "+avx2"],
        &["-mattr=+avx2"],
    );
    assert!(art.ir_unopt.contains("<4 x double>"));
    assert!(art.ir_unopt.contains("<4 x i64>"));
    let fbody = disasm_function_body(&art.obj_disasm, "f64x4_add_mul");
    let ubody = disasm_function_body(&art.obj_disasm, "u64x4_add_vec");
    assert_contains_any(&fbody, &["vaddpd"], "AVX2 vaddpd");
    assert_contains_any(&ubody, &["vpaddq"], "AVX2 vpaddq");
}

#[test]
fn simd_15_fp16_f16x8_and_bf16x8_vectors() {
    let src = r#"
module SimdFp16Bf16
no_alloc

pub def f16x8_add_kernel(a: f16x8, b: f16x8) -> f16x8
  a + b
end

pub def bf16x8_mul_kernel(a: bf16x8, b: bf16x8) -> bf16x8
  a * b
end

def main -> Int64
  h1 = f16x8.splat(1.5_f16)
  h2 = f16x8.splat(2.5_f16)
  hr = f16x8_add_kernel(h1, h2)
  assert hr[0].to_f32 == 4.0_f32 && hr[7].to_f32 == 4.0_f32
  assert hr.sum.to_f32 == 32.0_f32

  b1 = bf16x8.splat(2.0_bf16)
  b2 = bf16x8.splat(3.0_bf16)
  br = bf16x8_mul_kernel(b1, b2)
  assert br[0].to_f32 == 6.0_f32 && br[7].to_f32 == 6.0_f32
  puts "FP16_BF16_VEC_OK"
  0
end
"#;
    let art = build_x86_64("simd_15", src, true, &["--lto", "none"], &[]);
    assert_eq!(art.bin_stdout.as_deref().unwrap().trim(), "FP16_BF16_VEC_OK");
    assert!(art.ir_unopt.contains("<8 x half>"));
    assert!(art.ir_unopt.contains("<8 x bfloat>"));
}

#[test]
fn simd_16_saturating_do_u8x16_add_and_sub_ir_and_x86_disasm() {
    let lib = r#"
module SimdSatU8x16
no_alloc

pub def u8x16_sadd(a: u8x16, b: u8x16) -> u8x16
  saturating do
    a + b
  end
end

pub def u8x16_ssub(a: u8x16, b: u8x16) -> u8x16
  saturating do
    a - b
  end
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[UInt8, 16] = FixedArray.filled(100_u8)
  bb: FixedArray[UInt8, 16] = FixedArray.filled(50_u8)
  aa[0] = 250_u8; bb[0] = 20_u8
  aa[1] = 10_u8;  bb[1] = 200_u8
  va = u8x16.from_array(aa)
  vb = u8x16.from_array(bb)

  sa = u8x16_sadd(va, vb)
  ss = u8x16_ssub(va, vb)
  assert sa[0] == 255_u8 && sa[1] == 210_u8 && sa[2] == 150_u8
  assert ss[0] == 230_u8 && ss[1] == 0_u8   && ss[2] == 50_u8

  # Method form `.sat_add` / `.sat_sub` must match `saturating do`
  assert va.sat_add(vb)[0] == 255_u8
  assert va.sat_sub(vb)[1] == 0_u8
  puts "SAT_U8X16_OK"
  0
end
"#
    );
    let out = run_dm("simd_16_run", &main_src, &[]);
    assert_eq!(out.trim(), "SAT_U8X16_OK");

    let art = build_x86_64("simd_16_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("@llvm.uadd.sat.v16i8"));
    assert!(art.ir_unopt.contains("@llvm.usub.sat.v16i8"));
    let add_dis = disasm_function_body(&art.obj_disasm, "u8x16_sadd");
    let sub_dis = disasm_function_body(&art.obj_disasm, "u8x16_ssub");
    assert_contains_any(&add_dis, &["paddusb", "vpaddusb"], "u8x16 paddusb");
    assert_contains_any(&sub_dis, &["psubusb", "vpsubusb"], "u8x16 psubusb");
}

#[test]
fn simd_17_saturating_do_i8x16_add_and_sub_ir_and_x86_disasm() {
    let lib = r#"
module SimdSatI8x16
no_alloc

pub def i8x16_sadd(a: i8x16, b: i8x16) -> i8x16
  saturating do
    a + b
  end
end

pub def i8x16_ssub(a: i8x16, b: i8x16) -> i8x16
  saturating do
    a - b
  end
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[Int8, 16] = FixedArray.filled(10_i8)
  bb: FixedArray[Int8, 16] = FixedArray.filled(5_i8)
  aa[0] = 120_i8;  bb[0] = 30_i8
  aa[1] = -120_i8; bb[1] = -30_i8
  aa[2] = -100_i8; bb[2] = 50_i8
  va = i8x16.from_array(aa)
  vb = i8x16.from_array(bb)

  sa = i8x16_sadd(va, vb)
  ss = i8x16_ssub(va, vb)
  assert sa[0] == 127_i8 && sa[1] == -128_i8 && sa[3] == 15_i8
  assert ss[2] == -128_i8 && ss[0] == 90_i8  && ss[3] == 5_i8
  puts "SAT_I8X16_OK"
  0
end
"#
    );
    let out = run_dm("simd_17_run", &main_src, &[]);
    assert_eq!(out.trim(), "SAT_I8X16_OK");

    let art = build_x86_64("simd_17_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("@llvm.sadd.sat.v16i8"));
    assert!(art.ir_unopt.contains("@llvm.ssub.sat.v16i8"));
    let add_dis = disasm_function_body(&art.obj_disasm, "i8x16_sadd");
    let sub_dis = disasm_function_body(&art.obj_disasm, "i8x16_ssub");
    assert_contains_any(&add_dis, &["paddsb", "vpaddsb"], "i8x16 paddsb");
    assert_contains_any(&sub_dis, &["psubsb", "vpsubsb"], "i8x16 psubsb");
}

#[test]
fn simd_18_saturating_do_i32x4_and_u32x4_saturation() {
    let src = r#"
module SimdSat32x4
no_alloc

pub def i32x4_sadd(a: i32x4, b: i32x4) -> i32x4
  saturating do
    a + b
  end
end

pub def u32x4_ssub(a: u32x4, b: u32x4) -> u32x4
  saturating do
    a - b
  end
end

def main -> Int64
  ia = i32x4.splat(2000000000_i32)
  ib = i32x4.splat(1000000000_i32)
  ir = i32x4_sadd(ia, ib)
  assert ir[0] == 2147483647_i32 && ir[3] == 2147483647_i32

  ua = u32x4.splat(10_u32)
  ub = u32x4.splat(99_u32)
  ur = u32x4_ssub(ua, ub)
  assert ur[0] == 0_u32 && ur[3] == 0_u32
  puts "SAT_32X4_OK"
  0
end
"#;
    let art = build_x86_64("simd_18", src, true, &["--lto", "none"], &[]);
    assert_eq!(art.bin_stdout.as_deref().unwrap().trim(), "SAT_32X4_OK");
    assert!(art.ir_unopt.contains("@llvm.sadd.sat.v4i32"));
    assert!(art.ir_unopt.contains("@llvm.usub.sat.v4i32"));
}

#[test]
fn simd_19_bitmask_u8x16_cmp_msb_and_pmovmskb_disasm() {
    let lib = r#"
module SimdBitmaskU8x16
no_alloc

pub def scan_needle(v: u8x16, needle: UInt8) -> UInt64
  (v == needle).bitmask
end

pub def high_bit_mask(v: u8x16) -> UInt64
  v.bitmask
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  buf: FixedArray[UInt8, 16] = FixedArray.filled(0x20_u8)
  buf[1] = 0x2C_u8
  buf[5] = 0x2C_u8
  buf[15] = 0x2C_u8
  buf[3] = 0x80_u8
  buf[12] = 0xFF_u8
  v = u8x16.from_array(buf)

  m = scan_needle(v, 0x2C_u8)
  assert m == ((1_u64 << 1_u64) | (1_u64 << 5_u64) | (1_u64 << 15_u64))

  idx_sum: UInt64 = 0_u64
  for b in m.ones
    idx_sum += b
  end
  assert idx_sum == 21_u64

  msb = high_bit_mask(v)
  assert msb == ((1_u64 << 3_u64) | (1_u64 << 12_u64))
  puts "BITMASK_PMOVMSKB_OK"
  0
end
"#
    );
    let out = run_dm("simd_19_run", &main_src, &[]);
    assert_eq!(out.trim(), "BITMASK_PMOVMSKB_OK");

    let art = build_x86_64("simd_19_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("bitcast <16 x i1>"));
    let body = disasm_function_body(&art.obj_disasm, "scan_needle");
    assert_contains_any(&body, &["pcmpeqb", "vpcmpeqb"], "u8x16 pcmpeqb");
    assert_contains_any(&body, &["pmovmskb", "vpmovmskb"], "u8x16 pmovmskb");
}

#[test]
fn simd_20_bitmask_f32x4_and_f64x2_movmsk_disasm() {
    let lib = r#"
module SimdBitmaskFloat
no_alloc

pub def f32x4_pos_mask(v: f32x4) -> UInt64
  (v > f32x4.splat(0.0_f32)).bitmask
end

pub def f64x2_neg_mask(v: f64x2) -> UInt64
  (v < f64x2.splat(0.0)).bitmask
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  fa: FixedArray[Float32, 4] = FixedArray.filled(0.0_f32)
  fa[0] = -1.0_f32; fa[1] = 2.5_f32; fa[2] = 0.0_f32; fa[3] = 9.0_f32
  fm = f32x4_pos_mask(f32x4.from_array(fa))
  assert fm == ((1_u64 << 1_u64) | (1_u64 << 3_u64))

  da: FixedArray[Float64, 2] = FixedArray.filled(0.0)
  da[0] = -0.25; da[1] = 4.0
  dm = f64x2_neg_mask(f64x2.from_array(da))
  assert dm == 1_u64
  puts "FLOAT_MOVMSK_OK"
  0
end
"#
    );
    let out = run_dm("simd_20_run", &main_src, &[]);
    assert_eq!(out.trim(), "FLOAT_MOVMSK_OK");

    let art = build_x86_64("simd_20_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("bitcast <4 x i1>"));
    assert!(art.ir_unopt.contains("bitcast <2 x i1>"));
    let f32_body = disasm_function_body(&art.obj_disasm, "f32x4_pos_mask");
    let f64_body = disasm_function_body(&art.obj_disasm, "f64x2_neg_mask");
    assert_contains_any(&f32_body, &["movmskps", "vmovmskps"], "f32x4 movmskps");
    assert_contains_any(&f64_body, &["movmskpd", "vmovmskpd"], "f64x2 movmskpd");
}

#[test]
fn simd_21_shuffle_u8x16_ssse3_pshufb_and_zeroing_high_bit() {
    let src = r#"
module SimdShuffleU8x16
no_alloc

pub def lut_lookup(tbl: u8x16, idx: u8x16) -> u8x16
  dispatch cpu
    when x86_64("ssse3")
      tbl.shuffle(idx)
    when aarch64("neon")
      tbl.shuffle(idx)
    else
      tbl.shuffle(idx)
  end
end

def main -> Int64
  t: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  i: Size = 0_u64
  while i < 16_u64
    t[i] = ((i + 1_u64) * 10_u64).to_u8
    i += 1_u64
  end
  idx: FixedArray[UInt8, 16] = FixedArray.filled(0x80_u8)
  idx[0] = 15_u8
  idx[1] = 0_u8
  idx[2] = 7_u8
  idx[3] = 0xFF_u8

  out = lut_lookup(u8x16.from_array(t), u8x16.from_array(idx))
  assert out[0] == 160_u8
  assert out[1] == 10_u8
  assert out[2] == 80_u8
  assert out[3] == 0_u8
  assert out[4] == 0_u8
  puts "PSHUFB_128_OK"
  0
end
"#;
    let art = build_x86_64("simd_21", src, true, &["--lto", "none"], &[]);
    assert_eq!(art.bin_stdout.as_deref().unwrap().trim(), "PSHUFB_128_OK");
    assert!(art.ir_unopt.contains("@llvm.x86.ssse3.pshuf.b.128"));
    assert_contains_any(&art.obj_disasm, &["pshufb", "vpshufb"], "u8x16 pshufb");
}

#[test]
fn simd_22_shuffle_u8x32_avx2_vpshufb_ir_and_disasm() {
    let src = r#"
module SimdShuffleU8x32
no_alloc

pub def lut32(tbl: u8x32, idx: u8x32) -> u8x32
  dispatch cpu
    when x86_64("avx2")
      tbl.shuffle(idx)
    else
      tbl.shuffle(idx)
  end
end

def main -> Int64
  t: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i: Size = 0_u64
  while i < 32_u64
    t[i] = (i + 1_u64).to_u8
    i += 1_u64
  end
  idx: FixedArray[UInt8, 32] = FixedArray.filled(0x80_u8)
  idx[0] = 3_u8
  idx[1] = 0_u8
  idx[16] = 2_u8
  idx[17] = 15_u8
  out = lut32(u8x32.from_array(t), u8x32.from_array(idx))
  assert out[0] == 4_u8 && out[1] == 1_u8 && out[2] == 0_u8
  assert out[16] == 19_u8 && out[17] == 32_u8 && out[18] == 0_u8
  puts "VPSHUFB_256_OK"
  0
end
"#;
    let art = build_x86_64("simd_22", src, true, &["--lto", "none"], &[]);
    assert_eq!(art.bin_stdout.as_deref().unwrap().trim(), "VPSHUFB_256_OK");
    assert!(art.ir_unopt.contains("@llvm.x86.avx2.pshuf.b"));
    assert_contains_any(&art.obj_disasm, &["vpshufb"], "AVX2 vpshufb");
}

#[test]
fn simd_23_dot_i8x16_signed_and_unsigned_quantized() {
    let lib = r#"
module SimdDotI8x16
no_alloc

pub def quantized_dot_signed(a: i8x16, b: i8x16) -> Int32
  a.dot_i8x16(b)
end

pub def quantized_dot_unsigned(a: u8x16, b: u8x16) -> Int32
  a.dot_i8x16(b)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  aa: FixedArray[Int8, 16] = FixedArray.filled(0_i8)
  bb: FixedArray[Int8, 16] = FixedArray.filled(0_i8)
  i: Size = 0_u64
  while i < 16_u64
    aa[i] = (i.to_i64 - 8).to_i8
    bb[i] = 10_i8
    i += 1_u64
  end
  d1 = quantized_dot_signed(i8x16.from_array(aa), i8x16.from_array(bb))
  assert d1 == -80_i32

  d2 = quantized_dot_signed(i8x16.splat(100_i8), i8x16.splat(100_i8))
  assert d2 == 160000_i32

  d3 = quantized_dot_unsigned(u8x16.splat(200_u8), u8x16.splat(2_u8))
  assert d3 == 6400_i32
  puts "DOT_I8X16_OK"
  0
end
"#
    );
    let out = run_dm("simd_23_run", &main_src, &[]);
    assert_eq!(out.trim(), "DOT_I8X16_OK");

    let art = build_x86_64("simd_23_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("sext <16 x i8>"));
    assert!(art.ir_unopt.contains("zext <16 x i8>"));
    assert!(art.ir_unopt.contains("@llvm.vector.reduce.add.v16i32"));
    let body = disasm_function_body(&art.obj_disasm, "quantized_dot_signed");
    assert_contains_any(
        &body,
        &["pmaddwd", "vpmaddwd", "pmulld", "vpmulld", "pmullw", "vpmullw"],
        "quantized dot vector multiply",
    );
}

#[test]
fn simd_24_load_store_aligned_and_unaligned_offsets() {
    let src = r#"
module SimdLoadStore
no_alloc

#[repr(C, align(16))]
struct AlignedBuf32
  bytes: FixedArray[UInt8, 32]
end

pub def copy_aligned_16(dst: RawPtr, src: RawPtr)
  v = u8x16.load_aligned(src)
  v.store_aligned(dst)
end

def main -> Int64
  src = AlignedBuf32.new(bytes: FixedArray.filled(0_u8))
  dst = AlignedBuf32.new(bytes: FixedArray.filled(0_u8))
  i: Size = 0_u64
  while i < 32_u64
    src.bytes[i] = (i * 3_u64 + 1_u64).to_u8
    i += 1_u64
  end

  copy_aligned_16(Mem.addr_of(mut dst.bytes), Mem.addr_of(src.bytes))
  assert dst.bytes[0] == 1_u8 && dst.bytes[15] == 46_u8 && dst.bytes[16] == 0_u8

  v_off = u8x16.load(Mem.addr_of(src.bytes), 5)
  v_off.store(Mem.addr_of(mut dst.bytes), 16)
  assert dst.bytes[16] == 16_u8 && dst.bytes[31] == 61_u8

  fbuf: FixedArray[Float32, 4] = FixedArray.filled(0.0_f32)
  f32x4.splat(7.25_f32).store(Mem.addr_of(mut fbuf))
  fl = f32x4.load(Mem.addr_of(fbuf))
  assert fl[0] == 7.25_f32 && fl[3] == 7.25_f32
  puts "LOAD_STORE_OK"
  0
end
"#;
    let art = build_x86_64("simd_24", src, true, &["--lto", "none"], &[]);
    assert_eq!(art.bin_stdout.as_deref().unwrap().trim(), "LOAD_STORE_OK");
    assert!(art.ir_unopt.contains("load <16 x i8>, ptr"));
    assert!(art.ir_unopt.contains("align 16"));
    assert!(art.ir_unopt.contains("align 1"));
    assert!(art.ir_unopt.contains("store <16 x i8>"));
}

#[test]
fn simd_25_vector_stream_store_nontemporal_ir_and_movnt_disasm() {
    let lib = r#"
module SimdStreamStore
no_alloc

pub def nt_write_vec(dst: RawPtr, v: u8x16)
  v.stream_store(dst)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
#[repr(C, align(16))]
struct Aligned16
  data: FixedArray[UInt8, 16]
end

def main -> Int64
  buf = Aligned16.new(data: FixedArray.filled(0_u8))
  v = u8x16.splat(0xA5_u8)
  nt_write_vec(Mem.addr_of(mut buf.data), v)
  assert buf.data[0] == 0xA5_u8 && buf.data[15] == 0xA5_u8
  puts "VEC_STREAM_STORE_OK"
  0
end
"#
    );
    let out = run_dm("simd_25_run", &main_src, &[]);
    assert_eq!(out.trim(), "VEC_STREAM_STORE_OK");

    let art = build_x86_64("simd_25_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("!nontemporal !"));
    let body = disasm_function_body(&art.obj_disasm, "nt_write_vec");
    assert_contains_any(
        &body,
        &["movntdq", "vmovntdq", "movntps", "vmovntps"],
        "vector nontemporal movntdq",
    );
}

#[test]
fn simd_26_masked_select_and_branchless_blend_patterns() {
    let src = r#"
module SimdMaskBlend
no_alloc

import std.core.simd

def main -> Int64
  aa: FixedArray[Int32, 4] = FixedArray.filled(0_i32)
  bb: FixedArray[Int32, 4] = FixedArray.filled(0_i32)
  aa[0] = 10_i32; aa[1] = 50_i32; aa[2] = 5_i32;  aa[3] = 80_i32
  bb[0] = 20_i32; bb[1] = 30_i32; bb[2] = 15_i32; bb[3] = 40_i32
  va = i32x4.from_array(aa)
  vb = i32x4.from_array(bb)

  gt_mask = (va > vb).bitmask
  assert gt_mask == ((1_u64 << 1_u64) | (1_u64 << 3_u64))

  out: FixedArray[Int32, 4] = FixedArray.filled(0_i32)
  i: Size = 0_u64
  while i < 4_u64
    out[i] = if ((gt_mask >> i) & 1_u64) != 0_u64 then va[i.to_i64] else vb[i.to_i64] end
    i += 1_u64
  end
  blended = i32x4.from_array(out)
  assert blended[0] == 20_i32 && blended[1] == 50_i32 && blended[2] == 15_i32 && blended[3] == 80_i32

  vmax = va.max(vb)
  eq_mask = (blended == vmax).bitmask
  assert eq_mask == 0xF_u64

  hay = "0123456789abcdefXYZ_needle_here".as_bytes
  pos = simd.find_byte(hay, 88_u8)
  assert pos == 16
  assert simd.find_byte(hay, 0xFF_u8) == -1
  assert simd.eq_byte_mask16(u8x16.splat(7_u8), 7_u8) == 0xFFFF_u64
  puts "MASK_BLEND_SCAN_OK"
  0
end
"#;
    let out = run_dm("simd_26", src, &[]);
    assert_eq!(out.trim(), "MASK_BLEND_SCAN_OK");
}

#[test]
fn simd_27_stdlib_vec4f64_vec4f32_vec4i32_vec16u8_e2e() {
    let src = r#"
module SimdStdlibE2e
no_alloc

import std.core.simd

def main -> Int64
  a64 = Vec4f64.from4(1.0, 2.0, 3.0, 4.0)
  b64 = Vec4f64.splat(2.0)
  assert a64.add(b64).hsum == 18.0
  assert a64.sub(b64).get(0_u64) == -1.0
  assert a64.mul(b64).get(3_u64) == 8.0
  assert a64.fma(b64, Vec4f64.splat(1.0)).hsum == 24.0
  assert a64.dot(b64) == 20.0
  assert a64.clamp(1.5, 3.5).get(0_u64) == 1.5
  assert a64.clamp(1.5, 3.5).get(3_u64) == 3.5

  a32 = Vec4f32.from4(1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32)
  b32 = Vec4f32.splat(3.0_f32)
  assert a32.dot(b32) == 30.0_f32
  assert a32.fma(b32, Vec4f32.splat(1.0_f32)).hsum == 34.0_f32

  ai = Vec4i32.from4(2_i32, -3_i32, 4_i32, -5_i32)
  bi = Vec4i32.splat(10_i32)
  assert ai.dot(bi) == -20_i32
  assert ai.add(bi).hsum == 38_i32

  u1 = Vec16u8.splat(250_u8)
  u2 = Vec16u8.splat(20_u8)
  assert u1.saturating_add(u2).get(0_u64) == 255_u8
  assert u2.saturating_sub(u1).get(0_u64) == 0_u8
  assert u1.eq_mask(u1) == 0xFFFF_u16
  assert u1.sad(u2) == 3680_u64
  assert u1.min(u2).get(0_u64) == 20_u8
  assert u1.max(u2).get(0_u64) == 250_u8
  assert u1.clamp(10_u8, 100_u8).get(0_u64) == 100_u8

  # Vec16u8.shuffle regression (#21.1: unannotated `res = dispatch cpu ...` returning u8x16)
  lut = Vec16u8.zero
  lut.set!(0_u64, 11_u8)
  lut.set!(1_u64, 22_u8)
  lut.set!(2_u64, 33_u8)
  idx = Vec16u8.splat(0x80_u8)
  idx.set!(0_u64, 2_u8)
  idx.set!(1_u64, 0_u8)
  sh = lut.shuffle(idx)
  assert sh.get(0_u64) == 33_u8 && sh.get(1_u64) == 11_u8 && sh.get(2_u64) == 0_u8

  assert simd.dot_i8x16(i8x16.splat(4_i8), i8x16.splat(-3_i8)) == -192_i32
  puts "STD_SIMD_E2E_OK"
  0
end
"#;
    let art = build_x86_64("simd_27", src, true, &["--lto", "none"], &[]);
    assert_eq!(art.bin_stdout.as_deref().unwrap().trim(), "STD_SIMD_E2E_OK");
    assert!(art.ir_unopt.contains("<4 x double>"));
    assert!(art.ir_unopt.contains("<4 x float>"));
    assert!(art.ir_unopt.contains("<4 x i32>"));
    assert!(art.ir_unopt.contains("<16 x i8>"));
}

#[test]
fn simd_28_lane_insert_roundtrip_and_splat_shufflevector_ir() {
    let src = r#"
module SimdLaneInsert
no_alloc

pub def replace_lane_i32x4(v: i32x4, lane: Size, val: Int32) -> i32x4
  arr = v.to_array
  arr[lane] = val
  i32x4.from_array(arr)
end

pub def make_splat_f64x2(x: Float64) -> f64x2
  f64x2.splat(x)
end

def main -> Int64
  v = i32x4.splat(10_i32)
  v2 = replace_lane_i32x4(v, 2_u64, 999_i32)
  assert v2[0] == 10_i32 && v2[1] == 10_i32 && v2[2] == 999_i32 && v2[3] == 10_i32

  d = make_splat_f64x2(3.25)
  assert d[0] == 3.25 && d[1] == 3.25
  puts "LANE_INSERT_SPLAT_OK"
  0
end
"#;
    let art = build_x86_64("simd_28", src, true, &["--lto", "none"], &[]);
    assert_eq!(
        art.bin_stdout.as_deref().unwrap().trim(),
        "LANE_INSERT_SPLAT_OK"
    );
    assert!(art.ir_unopt.contains("insertelement <2 x double>"));
    assert!(art.ir_unopt.contains("shufflevector <2 x double>"));
}

// ============================================================================
// PILLAR 2: CPU Feature Dispatch, Multiversioning, `#[cfg]`, `std.core.cpu`,
// Hardware CRC32C & CryptoHw (Tests 29..=50)
// ============================================================================

#[test]
fn cpu_29_dispatch_cpu_x86_64_multi_arm_runtime_and_outlined_ir() {
    let src = r#"
module DispatchCpuMultiArm
no_alloc

pub def compute_dispatched(a: u8x16, b: u8x16) -> UInt64
  dispatch cpu
    when x86_64("avx2", "fma")
      ((a + b) == 30_u8).bitmask
    when x86_64("sse4.2")
      ((a + b) == 30_u8).bitmask
    when aarch64("neon")
      ((a + b) == 30_u8).bitmask
    else
      ((a + b) == 30_u8).bitmask
  end
end

def main -> Int64
  r = compute_dispatched(u8x16.splat(12_u8), u8x16.splat(18_u8))
  assert r == 0xFFFF_u64
  puts "DISPATCH_MULTI_OK"
  0
end
"#;
    let art = build_x86_64("cpu_29", src, true, &["--lto", "none"], &[]);
    assert_eq!(
        art.bin_stdout.as_deref().unwrap().trim(),
        "DISPATCH_MULTI_OK"
    );
    assert!(art.ir_unopt.contains("@dm_cpu_mask_matches"));
    assert!(art.ir_unopt.contains("@dm_cpudisp_"));
    assert!(art.ir_unopt.contains("noinline"));
    assert!(art.ir_unopt.contains("+avx2,+ssse3,+fma"));
    assert!(art.ir_unopt.contains("+sse4.2,+crc32"));
}

#[test]
fn cpu_30_dispatch_cpu_arch_filtering_and_fallback() {
    let src = r#"
module DispatchFallback
no_alloc

pub def pick_tag(x: Int64) -> Int64
  dispatch cpu
    when aarch64("sve2")
      x + 900
    else
      x + 42
  end
end

pub def dual_arch_path(x: Int64) -> Int64
  dispatch cpu
    when x86_64("sse4.2")
      x + 100
    when aarch64("neon")
      x + 200
    else
      x + 1
  end
end

def main -> Int64
  assert pick_tag(8) == 50
  r = dual_arch_path(5)
  assert r == 105 || r == 6
  puts "DISPATCH_FALLBACK_OK"
  0
end
"#;
    let x86 = build_x86_64("cpu_30_x86", src, true, &["--lto", "none"], &[]);
    assert_eq!(
        x86.bin_stdout.as_deref().unwrap().trim(),
        "DISPATCH_FALLBACK_OK"
    );
    assert!(!x86.ir_unopt.contains("+sve2"));
    assert!(!x86.ir_unopt.contains("+neon"));
    assert!(x86.ir_unopt.contains("+sse4.2"));

    let arm = build_arm64("cpu_30_arm", src, &["--lto", "none"]);
    assert!(!arm.ir_unopt.contains("+sse4.2"));
    assert!(arm.ir_unopt.contains("+neon"));
    assert!(arm.ir_unopt.contains("+sve2"));
}

#[test]
fn cpu_31_dispatch_cpu_captures_outer_locals_and_returns_struct() {
    let src = r#"
module DispatchCaptures
no_alloc

struct Pair
  a: Int64
  b: Int64
end

pub def make_pair(base: Int64, delta: Int64) -> Pair
  scale = base * 2
  dispatch cpu
    when x86_64("sse4.2")
      Pair.new(a: scale + delta, b: scale - delta)
    when aarch64("neon")
      Pair.new(a: scale + delta, b: scale - delta)
    else
      Pair.new(a: scale + delta, b: scale - delta)
  end
end

def main -> Int64
  p = make_pair(25, 7)
  assert p.a == 57 && p.b == 43
  puts "DISPATCH_CAPTURE_OK"
  0
end
"#;
    let out = run_dm("cpu_31", src, &[]);
    assert_eq!(out.trim(), "DISPATCH_CAPTURE_OK");
}

#[test]
fn cpu_32_multiversion_clones_and_dispatcher_x86_64() {
    let lib = r#"
module MultiversionX86
no_alloc

#[multiversion("x86_64:avx2,fma", "x86_64:sse4.2", "aarch64:neon")]
pub def mv_dot4(a: f64x4, b: f64x4) -> Float64
  a.dot(b)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  r = mv_dot4(f64x4.splat(2.0), f64x4.splat(3.5))
  assert r == 28.0
  puts "MV_X86_OK"
  0
end
"#
    );
    let out = run_dm("cpu_32_run", &main_src, &[]);
    assert_eq!(out.trim(), "MV_X86_OK");

    let art = build_x86_64("cpu_32_obj", lib, false, &["--lto", "none"], &[]);
    assert!(art.ir_unopt.contains("__mv_base"));
    assert!(art.ir_unopt.contains("__mv_0"));
    assert!(art.ir_unopt.contains("__mv_1"));
    assert!(art.ir_unopt.contains("@dm_cpu_mask_matches"));
    assert!(art.ir_unopt.contains("+avx2,+ssse3,+fma"));
    assert!(art.ir_unopt.contains("+sse4.2,+crc32"));
    assert!(
        art.obj_nm.contains("mv_dot4__mv_base"),
        "expected __mv_base symbol in nm:\n{}",
        art.obj_nm
    );
    assert!(
        art.obj_nm.contains("mv_dot4__mv_0"),
        "expected __mv_0 symbol in nm:\n{}",
        art.obj_nm
    );
    assert!(
        art.obj_nm.contains("mv_dot4__mv_1"),
        "expected __mv_1 symbol in nm:\n{}",
        art.obj_nm
    );
}

#[test]
fn cpu_33_multiversion_clones_and_dispatcher_arm64() {
    let src = r#"
module MultiversionArm64
no_alloc

#[multiversion("x86_64:avx2,fma", "aarch64:dotprod", "aarch64:neon")]
pub def mv_qdot(a: i8x16, b: i8x16) -> Int32
  a.dot_i8x16(b)
end
"#;
    let arm = build_arm64("cpu_33", src, &["--lto", "none"]);
    assert!(arm.readelf_h.contains("AArch64"));
    assert!(arm.ir_unopt.contains("__mv_base"));
    assert!(!arm.ir_unopt.contains("__mv_0"));
    assert!(arm.ir_unopt.contains("__mv_1"));
    assert!(arm.ir_unopt.contains("__mv_2"));
    assert!(arm.ir_unopt.contains("+dotprod"));
    assert!(arm.ir_unopt.contains("+neon"));
    assert!(arm.nm.contains("mv_qdot__mv_base"));
    assert!(arm.nm.contains("mv_qdot__mv_1"));
    assert!(arm.nm.contains("mv_qdot__mv_2"));
}

#[test]
fn cpu_34_multiversion_void_and_struct_return() {
    let src = r#"
module MultiversionVoidStruct
no_alloc

struct Acc
  sum: Int64
  count: Int64
end

#[multiversion("x86_64:sse4.2", "aarch64:neon")]
pub def mv_make_acc(x: Int64, n: Int64) -> Acc
  Acc.new(sum: x * n, count: n)
end

#[multiversion("x86_64:sse4.2", "aarch64:neon")]
pub def mv_bump!(mut a: Acc, delta: Int64)
  a.sum += delta
  a.count += 1
end

def main -> Int64
  a = mv_make_acc(10, 4)
  assert a.sum == 40 && a.count == 4
  mv_bump!(mut a, 15)
  assert a.sum == 55 && a.count == 5
  puts "MV_VOID_STRUCT_OK"
  0
end
"#;
    let art = build_x86_64("cpu_34", src, true, &["--lto", "none"], &[]);
    assert_eq!(
        art.bin_stdout.as_deref().unwrap().trim(),
        "MV_VOID_STRUCT_OK"
    );
    assert!(art.ir_unopt.contains("mv_make_acc__mv_0"));
    assert!(art.ir_unopt.contains("__mv_0"));
}

#[test]
fn cpu_35_cfg_arch_x86_64_vs_aarch64_conditional_compilation() {
    let src = r#"
module CfgArchTest
no_alloc

#[cfg(arch = "x86_64")]
pub def arch_magic -> Int64 = 8664

#[cfg(arch = "aarch64")]
pub def arch_magic -> Int64 = 6400

#[cfg(arch = "x86_64")]
pub def only_on_x86 -> Int64 = 111

#[cfg(arch = "aarch64")]
pub def only_on_arm64 -> Int64 = 222

def main -> Int64
  assert arch_magic == 8664
  assert only_on_x86 == 111
  assert Target.arch == "x86_64"
  puts "CFG_ARCH_X86_OK"
  0
end
"#;
    let x86 = build_x86_64("cpu_35_x86", src, true, &["--lto", "none"], &[]);
    assert_eq!(
        x86.bin_stdout.as_deref().unwrap().trim(),
        "CFG_ARCH_X86_OK"
    );
    assert!(x86.ir_unopt.contains("only_on_x86"));
    assert!(!x86.ir_unopt.contains("only_on_arm64"));

    let arm_src = r#"
module CfgArchArm
no_alloc

#[cfg(arch = "x86_64")]
pub def only_on_x86 -> Int64 = 111

#[cfg(arch = "aarch64")]
pub def only_on_arm64 -> Int64 = 222

#[cfg(target_arch = "aarch64")]
pub def arch_magic -> Int64 = 6400
"#;
    let arm = build_arm64("cpu_35_arm", arm_src, &["--lto", "none"]);
    assert!(arm.nm.contains("only_on_arm64"));
    assert!(arm.nm.contains("arch_magic"));
    assert!(!arm.nm.contains("only_on_x86"));
}

#[test]
fn cpu_36_cfg_os_and_family_cross_target_check() {
    let src = r#"
module CfgOsTest
no_alloc

#[cfg(os = "linux")]
pub def os_code -> Int64 = 1

#[cfg(os = "macos")]
pub def os_code -> Int64 = 2

#[cfg(windows)]
pub def os_code -> Int64 = 3

#[cfg(family = "unix")]
pub def is_unix_cfg -> Bool = true

#[cfg(not(unix))]
pub def is_unix_cfg -> Bool = false

def main -> Int64
  assert os_code == 1
  assert is_unix_cfg
  assert Target.is_unix? && !Target.is_windows? && !Target.is_wasm?
  assert Target.os == "linux" && Target.family == "unix"
  puts "CFG_OS_OK"
  0
end
"#;
    let out = run_dm("cpu_36_host", src, &[]);
    assert_eq!(out.trim(), "CFG_OS_OK");

    let dir = TestDir::new("cpu_36_targets");
    let lib_src = r#"
module CfgOsCross
no_alloc

#[cfg(windows)]
pub def platform_id -> Int64 = 3

#[cfg(os = "macos")]
pub def platform_id -> Int64 = 2

#[cfg(os = "linux")]
pub def platform_id -> Int64 = 1
"#;
    let p = dir.write_dm("os_cross.dm", lib_src);
    for target in ["x86_64-pc-windows-msvc", "aarch64-apple-darwin", "arm64"] {
        let chk = Command::new(dm_bin())
            .current_dir(repo_root())
            .args(["check", "--target", target, p.to_str().unwrap()])
            .output()
            .expect("dm check cross target");
        assert!(
            chk.status.success(),
            "dm check --target {target} failed:\n{}",
            String::from_utf8_lossy(&chk.stderr)
        );
    }
}

#[test]
fn cpu_37_cfg_all_any_not_and_no_alloc_combinators() {
    let src = r#"
module CfgCombinators
no_alloc

#[cfg(all(unix, arch = "x86_64", no_alloc))]
pub def matched_all -> Int64 = 777

#[cfg(any(os = "macos", os = "linux"))]
pub def matched_any -> Int64 = 888

#[cfg(not(any(windows, wasm)))]
pub def matched_not -> Int64 = 999

#[cfg(not(no_alloc))]
pub def alloc_only_fn -> Int64 = 123

def main -> Int64
  assert matched_all == 777
  assert matched_any == 888
  assert matched_not == 999
  puts "CFG_COMBINATORS_OK"
  0
end
"#;
    let art = build_x86_64("cpu_37", src, true, &["--lto", "none"], &[]);
    assert_eq!(
        art.bin_stdout.as_deref().unwrap().trim(),
        "CFG_COMBINATORS_OK"
    );
    assert!(!art.ir_unopt.contains("alloc_only_fn"));
}

#[test]
fn cpu_38_cfg_test_flag_conditional_items() {
    let src = r#"
module CfgTestFlag
no_alloc

#[cfg(test)]
def mode_tag -> Int64 = 99

#[cfg(not(test))]
def mode_tag -> Int64 = 11

def main -> Int64
  if mode_tag == 99
    puts "MODE:99"
  else
    puts "MODE:11"
  end
  0
end
"#;
    let normal_out = run_dm("cpu_38_normal", src, &[]);
    assert_eq!(normal_out.trim(), "MODE:11");
    let test_out = run_dm("cpu_38_test", src, &["--test"]);
    assert_eq!(test_out.trim(), "MODE:99");
}

#[test]
fn cpu_39_std_core_cpu_feature_mask_and_has_feature_runtime() {
    let src = r#"
module StdCpuDetect
no_alloc

import std.core.cpu

def main -> Int64
  mask = cpu.feature_mask
  assert mask != 0_u64
  assert cpu.has_feature?("sse2")
  assert cpu.mask_matches?(1_u64)
  assert !cpu.has_feature?("definitely_nonexistent_isa_ext")
  assert Cpu.feature_mask == mask
  assert Cpu.has_feature?("sse2")
  puts "STD_CPU_DETECT_OK"
  0
end
"#;
    let out = run_dm("cpu_39", src, &[]);
    assert_eq!(out.trim(), "STD_CPU_DETECT_OK");
}

#[test]
fn cpu_40_std_core_cpu_backoff_next_and_spin_pause() {
    let src = r#"
module StdCpuBackoff
no_alloc

import std.core.cpu

def main -> Int64
  assert cpu.backoff_next(0_u64, 64_u64) == 1_u64
  assert cpu.backoff_next(1_u64, 64_u64) == 2_u64
  assert cpu.backoff_next(2_u64, 64_u64) == 4_u64
  assert cpu.backoff_next(32_u64, 64_u64) == 64_u64
  assert cpu.backoff_next(40_u64, 64_u64) == 64_u64
  assert cpu.backoff_next(64_u64, 64_u64) == 64_u64
  assert cpu.backoff_next(100_u64, 64_u64) == 64_u64

  cpu.spin_hint
  cpu.spin_pause(8_u64)
  puts "CPU_BACKOFF_OK"
  0
end
"#;
    let out = run_dm("cpu_40", src, &[]);
    assert_eq!(out.trim(), "CPU_BACKOFF_OK");
}

#[test]
fn cpu_41_spin_hint_emits_pause_on_x86_64_and_yield_on_arm64() {
    let src = r#"
module SpinHintDualArch
no_alloc

import std.core.cpu

pub def do_spin
  cpu.spin_hint
  Cpu.spin_hint
end
"#;
    let x86 = build_x86_64("cpu_41_x86", src, false, &["--lto", "none"], &[]);
    assert!(x86.ir_unopt.contains("@llvm.x86.sse2.pause()"));
    assert!(!x86.ir_unopt.contains("call void @dm_cpu_spin_hint("));
    let x86_body = disasm_function_body(&x86.obj_disasm, "do_spin");
    assert_contains_any(&x86_body, &["pause"], "x86_64 pause instruction");
    assert!(!x86_body.contains("dm_cpu_spin_hint"));

    let arm = build_arm64("cpu_41_arm", src, &["--lto", "none"]);
    assert!(arm.ir_unopt.contains("asm sideeffect \"yield\""));
    assert!(!arm.ir_unopt.contains("call void @dm_cpu_spin_hint("));
    let arm_body = disasm_function_body(&arm.disasm, "do_spin");
    assert_contains_any(&arm_body, &["yield"], "arm64 yield instruction");
}

#[test]
fn cpu_42_cycles_emits_rdtsc_on_x86_64_and_cntvct_el0_on_arm64() {
    let lib = r#"
module CyclesDualArch
no_alloc

import std.core.cpu

pub def read_tsc -> UInt64
  cpu.cycles
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  t0 = read_tsc
  Cpu.spin_hint
  t1 = read_tsc
  assert t1 >= t0
  puts "CYCLES_OK"
  0
end
"#
    );
    let out = run_dm("cpu_42_run", &main_src, &[]);
    assert_eq!(out.trim(), "CYCLES_OK");

    let x86 = build_x86_64("cpu_42_x86", lib, false, &["--lto", "none"], &[]);
    assert!(x86.ir_unopt.contains("@llvm.readcyclecounter()"));
    assert!(!x86.ir_unopt.contains("call i64 @dm_cpu_cycles("));
    let x86_body = disasm_function_body(&x86.obj_disasm, "read_tsc");
    assert_contains_any(&x86_body, &["rdtsc"], "x86_64 rdtsc instruction");
    assert!(!x86_body.contains("dm_cpu_cycles"));

    let arm = build_arm64("cpu_42_arm", lib, &["--lto", "none"]);
    assert!(arm.ir_unopt.contains("@llvm.readcyclecounter()"));
    assert!(!arm.ir_unopt.contains("call i64 @dm_cpu_cycles("));
    let arm_body = disasm_function_body(&arm.disasm, "read_tsc");
    assert_contains_any(&arm_body, &["cntvct_el0"], "arm64 cntvct_el0 cycle counter");
}

#[test]
fn cpu_43_std_core_checksum_crc32c_known_vectors_and_lengths() {
    let src = r#"
module ChecksumCrc32cVectors
no_alloc

import std.core.checksum

def main -> Int64
  assert checksum.crc32c("123456789".as_bytes) == 0xE3069283_u32
  assert checksum.crc32c("".as_bytes) == 0_u32
  assert checksum.crc32_ieee("123456789".as_bytes) == 0xCBF43926_u32

  c3 = checksum.crc32c("abc".as_bytes)
  c8 = checksum.crc32c("12345678".as_bytes)
  c16 = checksum.crc32c("0123456789ABCDEF".as_bytes)
  assert c3 != 0_u32 && c8 != 0_u32 && c16 != 0_u32
  assert c8 != c16
  puts "CRC32C_VECTORS_OK"
  0
end
"#;
    let out = run_dm("cpu_43", src, &[]);
    assert_eq!(out.trim(), "CRC32C_VECTORS_OK");
}

#[test]
fn cpu_44_hw_crc32c_x86_64_sse42_ir_and_crc32_disasm() {
    let src = r#"
module HwCrc32cX86
no_alloc

import std.core.checksum

pub def crc32c_hw_step_u8(c: UInt32, b: UInt8) -> UInt32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u8(c, b)
    else
      CryptoHw.crc32c_u8(c, b)
  end
end

pub def crc32c_hw_step_u32(c: UInt32, w: UInt32) -> UInt32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u32(c, w)
    else
      CryptoHw.crc32c_u32(c, w)
  end
end

pub def crc32c_hw_step_u64(c: UInt32, q: UInt64) -> UInt32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u64(c, q)
    else
      CryptoHw.crc32c_u64(c, q)
  end
end

def main -> Int64
  c: UInt32 = 0xFFFFFFFF_u32
  c = crc32c_hw_step_u64(c, 0x3837363534333231_u64)
  c = crc32c_hw_step_u8(c, 0x39_u8)
  c = c ^ 0xFFFFFFFF_u32
  assert c == 0xE3069283_u32
  assert c == checksum.crc32c("123456789".as_bytes)

  c2: UInt32 = 0xFFFFFFFF_u32
  c2 = crc32c_hw_step_u32(c2, 0x34333231_u32)
  c2 = crc32c_hw_step_u32(c2, 0x38373635_u32)
  c2 = crc32c_hw_step_u8(c2, 0x39_u8) ^ 0xFFFFFFFF_u32
  assert c2 == 0xE3069283_u32
  puts "HW_CRC32C_X86_OK"
  0
end
"#;
    let art = build_x86_64("cpu_44", src, true, &["--lto", "none"], &[]);
    assert_eq!(art.bin_stdout.as_deref().unwrap().trim(), "HW_CRC32C_X86_OK");
    assert!(art.ir_unopt.contains("@llvm.x86.sse42.crc32.32.8"));
    assert!(art.ir_unopt.contains("@llvm.x86.sse42.crc32.32.32"));
    assert!(art.ir_unopt.contains("@llvm.x86.sse42.crc32.64.64"));
    assert_contains_any(&art.obj_disasm, &["crc32b"], "x86_64 crc32b");
    assert_contains_any(&art.obj_disasm, &["crc32l"], "x86_64 crc32l");
    assert_contains_any(&art.obj_disasm, &["crc32q"], "x86_64 crc32q");
}

#[test]
fn cpu_45_hw_crc32c_arm64_crc_ir_and_crc32c_disasm() {
    let src = r#"
module HwCrc32cArm64
no_alloc

pub def arm_crc_u8(c: UInt32, b: UInt8) -> UInt32
  dispatch cpu
    when aarch64("crc")
      CryptoHw.crc32c_u8(c, b)
    else
      CryptoHw.crc32c_u8(c, b)
  end
end

pub def arm_crc_u32(c: UInt32, w: UInt32) -> UInt32
  dispatch cpu
    when aarch64("crc")
      CryptoHw.crc32c_u32(c, w)
    else
      CryptoHw.crc32c_u32(c, w)
  end
end

pub def arm_crc_u64(c: UInt32, q: UInt64) -> UInt32
  dispatch cpu
    when aarch64("crc")
      CryptoHw.crc32c_u64(c, q)
    else
      CryptoHw.crc32c_u64(c, q)
  end
end
"#;
    let arm = build_arm64("cpu_45", src, &["--lto", "none"]);
    assert!(arm.readelf_h.contains("AArch64"));
    assert!(arm.ir_unopt.contains("@llvm.aarch64.crc32cb"));
    assert!(arm.ir_unopt.contains("@llvm.aarch64.crc32cw"));
    assert!(arm.ir_unopt.contains("@llvm.aarch64.crc32cx"));
    assert_contains_any(&arm.disasm, &["crc32cb"], "arm64 crc32cb");
    assert_contains_any(&arm.disasm, &["crc32cw"], "arm64 crc32cw");
    assert_contains_any(&arm.disasm, &["crc32cx"], "arm64 crc32cx");
}

#[test]
fn cpu_46_hw_crc32c_software_fallback_matches_hardware_exactly() {
    let src = r#"
module Crc32cSwVsHw
no_alloc

def crc_sw_u64(c: UInt32, q: UInt64) -> UInt32
  CryptoHw.crc32c_u64(c, q)
end

def crc_sw_u32(c: UInt32, w: UInt32) -> UInt32
  CryptoHw.crc32c_u32(c, w)
end

def crc_sw_u8(c: UInt32, b: UInt8) -> UInt32
  CryptoHw.crc32c_u8(c, b)
end

def crc_hw_u64(c: UInt32, q: UInt64) -> UInt32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u64(c, q)
    else
      CryptoHw.crc32c_u64(c, q)
  end
end

def crc_hw_u32(c: UInt32, w: UInt32) -> UInt32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u32(c, w)
    else
      CryptoHw.crc32c_u32(c, w)
  end
end

def crc_hw_u8(c: UInt32, b: UInt8) -> UInt32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u8(c, b)
    else
      CryptoHw.crc32c_u8(c, b)
  end
end

def main -> Int64
  seed: UInt32 = 0x12345678_u32
  assert crc_sw_u8(seed, 0xAB_u8) == crc_hw_u8(seed, 0xAB_u8)
  assert crc_sw_u32(seed, 0xDEADBEEF_u32) == crc_hw_u32(seed, 0xDEADBEEF_u32)
  assert crc_sw_u64(seed, 0x0123456789ABCDEF_u64) == crc_hw_u64(seed, 0x0123456789ABCDEF_u64)

  c = crc_sw_u64(0xFFFFFFFF_u32, 0x3837363534333231_u64)
  c = crc_sw_u8(c, 0x39_u8) ^ 0xFFFFFFFF_u32
  assert c == 0xE3069283_u32
  puts "CRC32C_SW_HW_MATCH_OK"
  0
end
"#;
    let out = run_dm("cpu_46", src, &[]);
    assert_eq!(out.trim(), "CRC32C_SW_HW_MATCH_OK");
}

#[test]
fn cpu_47_hw_clmul64_pclmulqdq_x86_64_and_pmull_arm64() {
    let src = r#"
module HwClmulDualArch
no_alloc

pub def gf2_mul(a: UInt64, b: UInt64) -> UInt128
  dispatch cpu
    when x86_64("pclmulqdq")
      CryptoHw.clmul64(a, b)
    when aarch64("pmull")
      CryptoHw.clmul64(a, b)
    else
      CryptoHw.clmul64(a, b)
  end
end

def main -> Int64
  assert gf2_mul(3_u64, 3_u64) == 5_u128
  assert gf2_mul(5_u64, 3_u64) == 15_u128
  hi = gf2_mul(0x8000000000000000_u64, 2_u64)
  assert (hi >> 64_u128).to_u64 == 1_u64 && hi.to_u64 == 0_u64
  puts "CLMUL_OK"
  0
end
"#;
    let x86 = build_x86_64("cpu_47_x86", src, true, &["--lto", "none"], &[]);
    assert_eq!(x86.bin_stdout.as_deref().unwrap().trim(), "CLMUL_OK");
    assert!(x86.ir_unopt.contains("@llvm.x86.pclmulqdq"));
    assert_contains_any(&x86.obj_disasm, &["pclmulqdq"], "x86_64 pclmulqdq");

    let arm = build_arm64("cpu_47_arm", src, &["--lto", "none"]);
    assert!(arm.ir_unopt.contains("@llvm.aarch64.neon.pmull64"));
    assert_contains_any(&arm.disasm, &["pmull"], "arm64 pmull");
}

#[test]
fn cpu_48_hw_bmi2_pext_pdep_x86_64_and_arm64_fallback() {
    let lib = r#"
module HwBmi2DualArch
no_alloc

pub def fast_pext(x: UInt64, m: UInt64) -> UInt64
  dispatch cpu
    when x86_64("bmi2")
      x.pext(m)
    else
      x.pext(m)
  end
end

pub def fast_pdep(x: UInt64, m: UInt64) -> UInt64
  dispatch cpu
    when x86_64("bmi2")
      x.pdep(m)
    else
      x.pdep(m)
  end
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  mask: UInt64 = 0x0F0F_00FF_0000_F0F0_u64
  val: UInt64  = 0xABCD_1234_5678_9EF1_u64
  ext = fast_pext(val, mask)
  dep = fast_pdep(ext, mask)
  assert dep == (val & mask)
  assert fast_pext(0b1011_0101_u64, 0b1111_0000_u64) == 0b1011_u64
  assert fast_pdep(0b1011_u64, 0b1111_0000_u64) == 0b1011_0000_u64
  puts "BMI2_PEXT_PDEP_OK"
  0
end
"#
    );
    let out = run_dm("cpu_48_run", &main_src, &[]);
    assert_eq!(out.trim(), "BMI2_PEXT_PDEP_OK");

    let x86 = build_x86_64("cpu_48_x86", lib, false, &["--lto", "none"], &[]);
    assert!(x86.ir_unopt.contains("@llvm.x86.bmi.pext.64"));
    assert!(x86.ir_unopt.contains("@llvm.x86.bmi.pdep.64"));
    assert_contains_any(&x86.obj_disasm, &["pext"], "x86_64 pext");
    assert_contains_any(&x86.obj_disasm, &["pdep"], "x86_64 pdep");

    let arm = build_arm64("cpu_48_arm", lib, &["--lto", "none"]);
    assert!(arm.readelf_h.contains("AArch64"));
    assert!(arm.nm.contains("fast_pext") && arm.nm.contains("fast_pdep"));
}

#[test]
fn cpu_49_hw_aes_rounds_x86_64_aesni_and_arm64_aese() {
    let src = r#"
module HwAesDualArch
no_alloc

pub def aes_enc(s: u8x16, rk: u8x16) -> u8x16
  dispatch cpu
    when x86_64("aes")
      CryptoHw.aes_enc_round(s, rk)
    when aarch64("aes")
      CryptoHw.aes_enc_round(s, rk)
    else
      s ^ rk
  end
end

pub def aes_dec(s: u8x16, rk: u8x16) -> u8x16
  dispatch cpu
    when x86_64("aes")
      CryptoHw.aes_dec_round(s, rk)
    when aarch64("aes")
      CryptoHw.aes_dec_round(s, rk)
    else
      s ^ rk
  end
end
"#;
    let x86 = build_x86_64("cpu_49_x86", src, false, &["--lto", "none"], &[]);
    assert!(x86.ir_unopt.contains("@llvm.x86.aesni.aesenc"));
    assert!(x86.ir_unopt.contains("@llvm.x86.aesni.aesdec"));
    assert_contains_any(&x86.obj_disasm, &["aesenc", "vaesenc"], "x86_64 aesenc");
    assert_contains_any(&x86.obj_disasm, &["aesdec", "vaesdec"], "x86_64 aesdec");

    let arm = build_arm64("cpu_49_arm", src, &["--lto", "none"]);
    assert!(arm.readelf_h.contains("AArch64"));
    assert_contains_any(&arm.disasm, &["aese"], "arm64 aese");
    assert_contains_any(&arm.disasm, &["aesmc"], "arm64 aesmc");
    assert_contains_any(&arm.disasm, &["aesd"], "arm64 aesd");
    assert_contains_any(&arm.disasm, &["aesimc"], "arm64 aesimc");
}

#[test]
fn cpu_50_hw_bit_ops_popcount_clz_ctz_rot_bitreverse_bswap_dual_arch() {
    let lib = r#"
module HwBitOpsDualArch
no_alloc

pub def bit_mix(x: UInt64) -> UInt64
  a = x.rotl(13_u64) ^ x.rotr(7_u64)
  x.bswap + a.bit_reverse + x.popcount + x.clz + x.ctz
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  assert 0x0123_4567_89AB_CDEF_u64.rotl(8_u64) == 0x2345_6789_ABCD_EF01_u64
  assert 0x0123_4567_89AB_CDEF_u64.rotr(8_u64) == 0xEF01_2345_6789_ABCD_u64
  assert 0x0102_0304_0506_0708_u64.bswap == 0x0807_0605_0403_0201_u64
  assert 0x8000_0000_0000_0000_u64.bit_reverse == 1_u64
  assert 0xF0F0_u64.popcount == 8_u64
  assert 16_u64.ctz == 4_u64
  assert 1_u64.clz == 63_u64
  assert bit_mix(0x123456789ABCDEF0_u64) != 0_u64
  puts "HW_BITOPS_OK"
  0
end
"#
    );
    let out = run_dm("cpu_50_run", &main_src, &[]);
    assert_eq!(out.trim(), "HW_BITOPS_OK");

    let x86 = build_x86_64(
        "cpu_50_x86",
        lib,
        false,
        &["--lto", "none"],
        &["-mattr=+popcnt"],
    );
    assert!(x86.ir_unopt.contains("@llvm.fshl.i64"));
    assert!(x86.ir_unopt.contains("@llvm.fshr.i64"));
    assert!(x86.ir_unopt.contains("@llvm.bitreverse.i64"));
    let x86_body = disasm_function_body(&x86.obj_disasm, "bit_mix");
    assert_contains_any(&x86_body, &["popcnt"], "x86_64 popcnt");
    assert_contains_any(&x86_body, &["bswap"], "x86_64 bswap");

    let arm = build_arm64("cpu_50_arm", lib, &["--lto", "none"]);
    let arm_body = disasm_function_body(&arm.disasm, "bit_mix");
    assert_contains_any(&arm_body, &["rbit"], "arm64 rbit");
    assert_contains_any(&arm_body, &["clz"], "arm64 clz");
    assert_contains_any(&arm_body, &["rev"], "arm64 rev");
}

// ============================================================================
// PILLAR 3: Low-Level Memory, MMIO Volatile, Prefetch, Non-Temporal Stores &
// Zeroize (Tests 51..=66)
// ============================================================================

#[test]
fn mem_51_mmio_volatile_read_write_u8_u16_u32_u64_runtime_and_ir() {
    let src = r#"
module MmioVolatileWidths
no_alloc

import std.core.mmio

def main -> Int64
  r8: UInt8 = 0_u8
  r16: UInt16 = 0_u16
  r32: UInt32 = 0_u32
  r64: UInt64 = 0_u64

  mmio.volatile_write_u8_ptr(Mem.addr_of(mut r8), 0x5A_u8)
  mmio.volatile_write_u16_ptr(Mem.addr_of(mut r16), 0xBEEF_u16)
  mmio.volatile_write_u32_ptr(Mem.addr_of(mut r32), 0xCAFEBABE_u32)
  mmio.volatile_write_u64_ptr(Mem.addr_of(mut r64), 0x0123456789ABCDEF_u64)

  assert mmio.volatile_read_u8_ptr(Mem.addr_of(r8)) == 0x5A_u8
  assert mmio.volatile_read_u16_ptr(Mem.addr_of(r16)) == 0xBEEF_u16
  assert mmio.volatile_read_u32_ptr(Mem.addr_of(r32)) == 0xCAFEBABE_u32
  assert mmio.volatile_read_u64_ptr(Mem.addr_of(r64)) == 0x0123456789ABCDEF_u64
  puts "MMIO_VOLATILE_WIDTHS_OK"
  0
end
"#;
    let art = build_x86_64("mem_51", src, true, &["--lto", "none"], &[]);
    assert_eq!(
        art.bin_stdout.as_deref().unwrap().trim(),
        "MMIO_VOLATILE_WIDTHS_OK"
    );
    assert!(art.ir_unopt.contains("store volatile i8"));
    assert!(art.ir_unopt.contains("store volatile i16"));
    assert!(art.ir_unopt.contains("store volatile i32"));
    assert!(art.ir_unopt.contains("store volatile i64"));
    assert!(art.ir_unopt.contains("load volatile i8"));
    assert!(art.ir_unopt.contains("load volatile i16"));
    assert!(art.ir_unopt.contains("load volatile i32"));
    assert!(art.ir_unopt.contains("load volatile i64"));
}

#[test]
fn mem_52_mmio_volatile_repeated_accesses_preserved_at_o2_and_o3_x86_64() {
    let src = r#"
module MmioVolatileNoElim
no_alloc

pub def mmio_burst_writes_and_reads(reg: RawPtr) -> UInt32
  Mem.volatile_write_u32(reg, 0x11110001_u32)
  Mem.volatile_write_u32(reg, 0x22220002_u32)
  Mem.volatile_write_u32(reg, 0x33330003_u32)
  Mem.volatile_write_u32(reg, 0x44440004_u32)
  a = Mem.volatile_read_u32(reg)
  b = Mem.volatile_read_u32(reg)
  c = Mem.volatile_read_u32(reg)
  a ^ b ^ c
end
"#;
    for opt in ["-O2", "-O3"] {
        let art = build_x86_64(
            &format!("mem_52_{}", opt.trim_start_matches('-')),
            src,
            false,
            &[opt, "--lto", "none"],
            &[opt],
        );
        let store_count = art.ir_opt.matches("store volatile i32").count();
        let load_count = art.ir_opt.matches("load volatile i32").count();
        assert_eq!(
            store_count, 4,
            "expected all 4 volatile stores preserved at {opt}, got {store_count}:\n{}",
            art.ir_opt
        );
        assert_eq!(
            load_count, 3,
            "expected all 3 volatile loads preserved at {opt}, got {load_count}:\n{}",
            art.ir_opt
        );
        let dis = disasm_function_body(&art.obj_disasm, "mmio_burst_writes_and_reads");
        let dis_low = dis.to_ascii_lowercase();
        for imm in ["11110001", "22220002", "33330003", "44440004"] {
            assert!(
                dis_low.contains(imm),
                "expected volatile write immediate 0x{imm} in x86_64 {opt} disasm:\n{dis}"
            );
        }
    }
}

#[test]
fn mem_53_mmio_volatile_repeated_accesses_preserved_on_arm64_o3() {
    let src = r#"
module MmioVolatileArm64O3
no_alloc

pub def arm_mmio_seq(reg: RawPtr) -> UInt32
  Mem.volatile_write_u32(reg, 0x10_u32)
  Mem.volatile_write_u32(reg, 0x20_u32)
  Mem.volatile_write_u32(reg, 0x30_u32)
  Mem.volatile_write_u32(reg, 0x40_u32)
  x = Mem.volatile_read_u32(reg)
  y = Mem.volatile_read_u32(reg)
  z = Mem.volatile_read_u32(reg)
  x + y + z
end
"#;
    let arm = build_arm64("mem_53", src, &["-O3", "--lto", "none"]);
    assert_eq!(arm.ir_opt.matches("store volatile i32").count(), 4);
    assert_eq!(arm.ir_opt.matches("load volatile i32").count(), 3);
    let body = disasm_function_body(&arm.disasm, "arm_mmio_seq");
    let str_count = body
        .lines()
        .filter(|l| l.contains("\tstr\t") || l.contains(" str "))
        .count();
    let ldr_count = body
        .lines()
        .filter(|l| l.contains("\tldr\t") || l.contains(" ldr "))
        .count();
    assert!(
        str_count >= 4,
        "expected >=4 ARM64 `str` instructions for 4 volatile writes at -O3, got {str_count}:\n{body}"
    );
    assert!(
        ldr_count >= 3,
        "expected >=3 ARM64 `ldr` instructions for 3 volatile reads at -O3, got {ldr_count}:\n{body}"
    );
}

#[test]
fn mem_54_mmio_hw_reg_wrappers_masked_bitfields_and_barriers() {
    let src = r#"
module MmioHwRegWrappers
no_alloc

import std.core.mmio

def main -> Int64
  backing8: UInt8 = 0xF0_u8
  r8 = HwMmioReg8.from_ptr_masked(Mem.addr_of(mut backing8), 0x0F_u8)
  r8.write!(0xFF_u8)
  assert r8.read == 0xFF_u8
  r8.clear_bits!(0xFF_u8)
  assert r8.read == 0xF0_u8
  r8.toggle_bits!(0x05_u8)
  assert r8.read == 0xF5_u8 && r8.test_bit?(0_u8) && !r8.test_bit?(1_u8)

  backing16: UInt16 = 0x1000_u16
  r16 = HwMmioReg16.from_ptr(Mem.addr_of(mut backing16))
  r16.set_bits!(0x0003_u16)
  assert r16.read == 0x1003_u16 && r16.test_bit?(12_u16)

  backing32: UInt32 = 0xAA00_0000_u32
  r32 = HwMmioReg32.from_ptr_masked(Mem.addr_of(mut backing32), 0x00FF_FFFF_u32)
  r32.write_field!(8_u32, 8_u32, 0x5C_u32)
  assert r32.read == 0xAA00_5C00_u32
  assert r32.read_field(8_u32, 8_u32) == 0x5C_u32

  backing64: UInt64 = 0_u64
  r64 = HwMmioReg64.from_ptr(Mem.addr_of(mut backing64))
  r64.write!(0x1122334455667788_u64)
  r64.write_field!(16_u64, 16_u64, 0xABCD_u64)
  assert r64.read_field(16_u64, 16_u64) == 0xABCD_u64

  mmio.compiler_barrier
  mmio.memory_barrier
  puts "HW_MMIO_WRAPPERS_OK"
  0
end
"#;
    let art = build_x86_64("mem_54", src, true, &["--lto", "none"], &[]);
    assert_eq!(
        art.bin_stdout.as_deref().unwrap().trim(),
        "HW_MMIO_WRAPPERS_OK"
    );
    assert!(art.ir_unopt.contains("fence syncscope(\"singlethread\") seq_cst"));
    assert!(art.ir_unopt.contains("fence seq_cst"));
}

#[test]
fn mem_55_mmio_simulated_reg_and_bitfield_helpers() {
    let src = r#"
module MmioSimRegs
no_alloc

import std.core.mmio

def main -> Int64
  assert mmio.align_reg32_up(0x1001_u64) == 0x1004_u64
  assert mmio.align_reg64_up(0x1001_u64) == 0x1008_u64
  assert mmio.reg32_offset(0x4000_0000_u64, 6_u64) == 0x4000_0018_u64
  assert mmio.reg64_offset(0x4000_0000_u64, 3_u64) == 0x4000_0018_u64

  assert mmio.mask32(4_u32, 4_u32) == 0xF0_u32
  v32 = mmio.insert32(0x12345678_u32, 8_u32, 8_u32, 0xAB_u32)
  assert v32 == 0x1234AB78_u32 && mmio.extract32(v32, 8_u32, 8_u32) == 0xAB_u32

  reg = MmioReg32.with_mask(0x4002_0000_u64, 0x8000_0000_u32, 0x0000_FFFF_u32)
  assert reg.aligned? && reg.address == 0x4002_0000_u64
  reg.write!(0x0000_1234_u32)
  assert reg.read == 0x8000_1234_u32
  reg.write_field!(4_u32, 8_u32, 0xFF_u32)
  assert reg.read_field(4_u32, 8_u32) == 0xFF_u32

  reg64 = MmioReg64.at(0x4002_0008_u64, 0_u64)
  reg64.set_bits!(0x100_u64)
  assert reg64.test_bit?(8_u64)
  puts "MMIO_SIM_OK"
  0
end
"#;
    let out = run_dm("mem_55", src, &[]);
    assert_eq!(out.trim(), "MMIO_SIM_OK");
}

#[test]
fn mem_56_prefetch_read_and_write_ir_and_x86_64_disasm() {
    let lib = r#"
module PrefetchX86
no_alloc

import std.core.mem

pub def prefetch_line_rw(p: RawPtr, q: RawPtr)
  mem.prefetch_read(p, 3)
  Mem.prefetch_read(p, 0)
  mem.prefetch_write(q, 3)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  buf: FixedArray[UInt64, 8] = FixedArray.filled(7_u64)
  prefetch_line_rw(Mem.addr_of(buf), Mem.addr_of(mut buf))
  assert buf[0] == 7_u64
  puts "PREFETCH_X86_OK"
  0
end
"#
    );
    let out = run_dm("mem_56_run", &main_src, &["--features", "+prfchw"]);
    assert_eq!(out.trim(), "PREFETCH_X86_OK");

    let art = build_x86_64(
        "mem_56_obj",
        lib,
        false,
        &["--lto", "none", "--features", "+prfchw"],
        &["-mattr=+prfchw"],
    );
    assert!(art.ir_unopt.contains("@llvm.prefetch.p0(ptr"));
    let body = disasm_function_body(&art.obj_disasm, "prefetch_line_rw");
    assert_contains_any(&body, &["prefetcht0"], "x86_64 prefetcht0");
    assert_contains_any(&body, &["prefetchnta"], "x86_64 prefetchnta");
    assert_contains_any(&body, &["prefetchw"], "x86_64 prefetchw");
}

#[test]
fn mem_57_prefetch_read_and_write_arm64_prfm_disasm() {
    let src = r#"
module PrefetchArm64
no_alloc

import std.core.mem

pub def arm_prefetch_rw(p: RawPtr, q: RawPtr)
  mem.prefetch_read(p, 3)
  mem.prefetch_write(q, 3)
end
"#;
    let arm = build_arm64("mem_57", src, &["--lto", "none"]);
    assert!(arm.readelf_h.contains("AArch64"));
    assert!(arm.ir_unopt.contains("@llvm.prefetch.p0(ptr"));
    let body = disasm_function_body(&arm.disasm, "arm_prefetch_rw");
    assert_contains_any(&body, &["prfm"], "arm64 prfm");
    assert_contains_any(&body, &["pldl1keep"], "arm64 pldl1keep");
    assert_contains_any(&body, &["pstl1keep"], "arm64 pstl1keep");
}

#[test]
fn mem_58_stream_store_u64_runtime_ir_x86_movnti_and_arm64_stnp() {
    let lib = r#"
module StreamStoreU64
no_alloc

import std.core.mem

pub def nt_write_u64(p: RawPtr, v: UInt64)
  mem.stream_store_u64!(p, v)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  slot: UInt64 = 0_u64
  nt_write_u64(Mem.addr_of(mut slot), 0xDEAD_BEEF_CAFE_BABE_u64)
  assert slot == 0xDEAD_BEEF_CAFE_BABE_u64
  puts "STREAM_STORE_U64_OK"
  0
end
"#
    );
    let out = run_dm("mem_58_run", &main_src, &[]);
    assert_eq!(out.trim(), "STREAM_STORE_U64_OK");

    let x86 = build_x86_64("mem_58_x86", lib, false, &["--lto", "none"], &[]);
    assert!(x86.ir_unopt.contains("store i64"));
    assert!(x86.ir_unopt.contains("!nontemporal !"));
    let x86_body = disasm_function_body(&x86.obj_disasm, "nt_write_u64");
    assert_contains_any(&x86_body, &["movnti"], "x86_64 movnti");

    let arm_src = r#"
module StreamStoreArm64
no_alloc

import std.core.mem

pub def arm_nt_write_pair(p: RawPtr, q: RawPtr, v1: UInt64, v2: UInt128)
  mem.stream_store_u64!(p, v1)
  mem.stream_store_u128!(q, v2)
end
"#;
    let arm = build_arm64("mem_58_arm", arm_src, &["--lto", "none"]);
    assert!(arm.ir_unopt.contains("!nontemporal !"));
    let arm_body = disasm_function_body(&arm.disasm, "arm_nt_write_pair");
    assert_contains_any(&arm_body, &["stnp"], "arm64 stnp non-temporal store pair");
}

#[test]
fn mem_59_stream_store_u128_runtime_ir_x86_and_arm64_stnp() {
    let lib = r#"
module StreamStoreU128
no_alloc

import std.core.mem

pub def nt_write_u128(p: RawPtr, v: UInt128)
  mem.stream_store_u128!(p, v)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
#[repr(C, align(16))]
struct Aligned128
  val: UInt128
end

def main -> Int64
  cell = Aligned128.new(val: 0_u128)
  expected: UInt128 = 0x1122_3344_5566_7788_99AA_BBCC_DDEE_FF00_u128
  nt_write_u128(Mem.addr_of(mut cell), expected)
  assert cell.val == expected
  puts "STREAM_STORE_U128_OK"
  0
end
"#
    );
    let out = run_dm("mem_59_run", &main_src, &[]);
    assert_eq!(out.trim(), "STREAM_STORE_U128_OK");

    let x86 = build_x86_64("mem_59_x86", lib, false, &["--lto", "none"], &[]);
    assert!(x86.ir_unopt.contains("store i128"));
    assert!(x86.ir_unopt.contains("!nontemporal !"));
    let x86_body = disasm_function_body(&x86.obj_disasm, "nt_write_u128");
    assert_contains_any(
        &x86_body,
        &["movnti", "movntdq", "vmovntdq"],
        "x86_64 u128 nontemporal store",
    );

    let arm = build_arm64("mem_59_arm", lib, &["--lto", "none"]);
    let arm_body = disasm_function_body(&arm.disasm, "nt_write_u128");
    assert_contains_any(&arm_body, &["stnp"], "arm64 stnp for stream_store_u128");
}

#[test]
fn mem_60_stream_copy_runtime_exact_transfer() {
    let src = r#"
module StreamCopyRuntime
no_alloc

import std.core.mem

#[repr(C, align(16))]
struct Buf128
  data: FixedArray[UInt8, 128]
end

def main -> Int64
  src = Buf128.new(data: FixedArray.filled(0_u8))
  dst = Buf128.new(data: FixedArray.filled(0_u8))
  i: Size = 0_u64
  while i < 128_u64
    src.data[i] = ((i * 7_u64 + 13_u64) & 255_u64).to_u8
    i += 1_u64
  end
  mem.stream_copy!(Mem.addr_of(mut dst.data), Mem.addr_of(src.data), 128_u64)
  j: Size = 0_u64
  while j < 128_u64
    assert dst.data[j] == src.data[j]
    j += 1_u64
  end
  puts "STREAM_COPY_OK"
  0
end
"#;
    let out = run_dm("mem_60", src, &[]);
    assert_eq!(out.trim(), "STREAM_COPY_OK");
}

#[test]
fn mem_61_volatile_zero_secure_64_and_256_preserved_at_o3() {
    let src = r#"
module VolatileZeroO3
no_alloc

import std.core.mem

pub def scrub_secret_buf(mut buf: FixedArray[UInt8, 64]) -> UInt8
  mem.zero_secure_64!(mut buf)
end

def main -> Int64
  s64: FixedArray[UInt8, 64] = FixedArray.filled(0xEE_u8)
  rem64 = scrub_secret_buf(mut s64)
  assert rem64 == 0_u8 && s64[0] == 0_u8 && s64[63] == 0_u8

  s256: FixedArray[UInt8, 256] = FixedArray.filled(0x77_u8)
  rem256 = mem.zero_secure_256!(mut s256)
  assert rem256 == 0_u8 && s256[0] == 0_u8 && s256[255] == 0_u8

  raw_buf: FixedArray[UInt8, 32] = FixedArray.filled(0xAB_u8)
  mem.zero_secure_ptr!(Mem.addr_of(mut raw_buf), 32_u64)
  assert raw_buf[0] == 0_u8 && raw_buf[31] == 0_u8
  puts "VOLATILE_ZERO_O3_OK"
  0
end
"#;
    let art = build_x86_64("mem_61", src, true, &["-O3", "--lto", "none"], &["-O3"]);
    assert_eq!(
        art.bin_stdout.as_deref().unwrap().trim(),
        "VOLATILE_ZERO_O3_OK"
    );
    assert!(
        art.ir_opt.contains("llvm.memset") && art.ir_opt.contains("i1 true)"),
        "expected volatile llvm.memset preserved at -O3"
    );
}

#[test]
fn mem_62_crypto_zeroize_and_zeroize_fixed_volatile_wipe() {
    let src = r#"
module CryptoZeroizeTest

import std.crypto

def main -> Int64
  arr = Array[UInt8].new
  i = 0
  while i < 32
    arr.push!(0xA5_u8)
    i += 1
  end
  assert arr[0] == 0xA5_u8 && arr[31] == 0xA5_u8
  crypto.zeroize!(mut arr)
  j = 0
  while j < 32
    assert arr[j] == 0_u8
    j += 1
  end

  k32: FixedArray[UInt8, 32] = FixedArray.filled(0x5C_u8)
  crypto.zeroize_fixed32!(mut k32)
  assert k32[0] == 0_u8 && k32[15] == 0_u8 && k32[31] == 0_u8

  k64: FixedArray[UInt8, 64] = FixedArray.filled(0x36_u8)
  crypto.zeroize_fixed64!(mut k64)
  assert k64[0] == 0_u8 && k64[63] == 0_u8
  puts "CRYPTO_ZEROIZE_OK"
  0
end
"#;
    let art = build_x86_64("mem_62", src, true, &["-O3", "--lto", "none"], &["-O3"]);
    assert_eq!(
        art.bin_stdout.as_deref().unwrap().trim(),
        "CRYPTO_ZEROIZE_OK"
    );
    assert!(art.ir_opt.contains("@dm_array_u8_zeroize"));
    assert!(art.ir_opt.contains("@dm_crypto_zeroize"));
}

#[test]
fn mem_63_ct_eq_64_and_ct_eq_bytes_volatile_reads_ir() {
    let src = r#"
module ConstantTimeEq
no_alloc

import std.core.mem

def main -> Int64
  a: FixedArray[UInt8, 64] = FixedArray.filled(0x42_u8)
  b: FixedArray[UInt8, 64] = FixedArray.filled(0x42_u8)
  assert mem.ct_eq_64?(a, b)
  b[63] = 0x43_u8
  assert !mem.ct_eq_64?(a, b)
  b[63] = 0x42_u8
  b[0] = 0x41_u8
  assert !mem.ct_eq_64?(a, b)

  assert mem.ct_eq_bytes?("secret-token-123".as_bytes, "secret-token-123".as_bytes)
  assert !mem.ct_eq_bytes?("secret-token-123".as_bytes, "secret-token-124".as_bytes)
  assert !mem.ct_eq_bytes?("short".as_bytes, "longer".as_bytes)
  puts "CT_EQ_OK"
  0
end
"#;
    let art = build_x86_64("mem_63", src, true, &["-O2", "--lto", "none"], &[]);
    assert_eq!(art.bin_stdout.as_deref().unwrap().trim(), "CT_EQ_OK");
    assert!(art.ir_opt.contains("load volatile i8"));
    assert!(art.ir_opt.contains("fence syncscope(\"singlethread\") seq_cst"));
}

#[test]
fn mem_64_repr_c_align16_and_align64_cacheline_layout() {
    let src = r#"
module ReprCAlign
no_alloc

#[repr(C, align(16))]
struct Align16
  a: UInt64
  b: UInt64
end

#[repr(C, align(64))]
struct CacheLineCounter
  count: UInt64
end

def main -> Int64
  assert Mem.align_of[Align16]() == 16_u64
  assert Mem.size_of[Align16]() == 16_u64
  assert Mem.align_of[CacheLineCounter]() == 64_u64
  assert Mem.size_of[CacheLineCounter]() == 64_u64
  c = CacheLineCounter.new(count: 123_u64)
  assert c.count == 123_u64
  puts "REPR_C_ALIGN_OK"
  0
end
"#;
    let out = run_dm("mem_64", src, &[]);
    assert_eq!(out.trim(), "REPR_C_ALIGN_OK");
}

#[test]
fn mem_65_atomic_ops_x86_64_ir_and_disasm() {
    let lib = r#"
module AtomicX86
no_alloc

pub def atomic_add_and_fence(p: RawPtr, delta: Int64) -> Int64
  prev = Atomic.fetch_add_i64(p, delta)
  Atomic.fence_seq_cst()
  prev
end

pub def atomic_cas64(p: RawPtr, exp: Int64, des: Int64) -> Bool
  Atomic.cas_i64(p, exp, des)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
#[repr(C, align(16))]
struct Atomic128Cell
  v: UInt128
end

def main -> Int64
  cell: Int64 = 10
  p = Mem.addr_of(mut cell)
  assert Atomic.load_i64(p) == 10
  Atomic.store_i64_release(p, 25)
  assert Atomic.load_i64_acquire(p) == 25
  assert atomic_add_and_fence(p, 15) == 25
  assert Atomic.load_i64(p) == 40
  assert atomic_cas64(p, 40, 99)
  assert !atomic_cas64(p, 40, 100)
  assert Atomic.load_i64(p) == 99

  c128 = Atomic128Cell.new(v: 0xAAAA_BBBB_CCCC_DDDD_1111_2222_3333_4444_u128)
  p128 = Mem.addr_of(mut c128)
  assert Atomic.cas_u128(p128, 0xAAAA_BBBB_CCCC_DDDD_1111_2222_3333_4444_u128, 77_u128)
  assert Atomic.load_u128(p128) == 77_u128
  puts "ATOMIC_X86_OK"
  0
end
"#
    );
    let out = run_dm("mem_65_run", &main_src, &["--features", "+cx16"]);
    assert_eq!(out.trim(), "ATOMIC_X86_OK");

    let art = build_x86_64(
        "mem_65_obj",
        lib,
        false,
        &["--lto", "none", "--features", "+cx16"],
        &["-mattr=+cx16"],
    );
    assert!(art.ir_unopt.contains("atomicrmw add ptr"));
    assert!(art.ir_unopt.contains("cmpxchg ptr"));
    assert!(art.ir_unopt.contains("fence seq_cst"));
    let add_dis = disasm_function_body(&art.obj_disasm, "atomic_add_and_fence");
    let cas_dis = disasm_function_body(&art.obj_disasm, "atomic_cas64");
    assert_contains_any(&add_dis, &["xadd"], "x86_64 lock xadd");
    assert_contains_any(&add_dis, &["mfence", "lock"], "x86_64 fence/lock");
    assert_contains_any(&cas_dis, &["cmpxchg"], "x86_64 lock cmpxchg");
}

#[test]
fn mem_66_atomic_arm64_lse_and_llsc_dmb_disasm() {
    let src = r#"
module AtomicArm64
no_alloc

pub def arm_atomic_add(p: RawPtr, d: Int64) -> Int64
  Atomic.fetch_add_i64(p, d)
end

pub def arm_atomic_cas(p: RawPtr, e: Int64, d: Int64) -> Bool
  Atomic.cas_i64(p, e, d)
end

pub def arm_fence
  Atomic.fence_seq_cst()
end
"#;
    let lse = build_arm64("mem_66_lse", src, &["-O2", "--lto", "none"]);
    assert!(lse.readelf_h.contains("AArch64"));
    let add_lse = disasm_function_body(&lse.disasm, "arm_atomic_add");
    let cas_lse = disasm_function_body(&lse.disasm, "arm_atomic_cas");
    let fence_dis = disasm_function_body(&lse.disasm, "arm_fence");
    assert_contains_any(&add_lse, &["ldaddal"], "arm64 LSE ldaddal");
    assert_contains_any(&cas_lse, &["casal"], "arm64 LSE casal");
    assert_contains_any(&fence_dis, &["dmb"], "arm64 dmb fence");

    let llsc = build_arm64(
        "mem_66_llsc",
        src,
        &["-O2", "--cpu", "generic", "--features", "-lse", "--lto", "none"],
    );
    let add_llsc = disasm_function_body(&llsc.disasm, "arm_atomic_add");
    assert_contains_any(&add_llsc, &["ldaxr"], "arm64 LL/SC ldaxr");
    assert_contains_any(&add_llsc, &["stlxr"], "arm64 LL/SC stlxr");
}

// ============================================================================
// PILLAR 4: Cross-Target ARM64 (AArch64) & x86_64 Codegen, ELF Headers,
// Symbols & Bare-Metal `no_alloc` Verification (Tests 67..=85)
// ============================================================================

#[test]
fn arch_67_elf_header_x86_64_machine_and_class() {
    let src = r#"
module ElfX86Check
no_alloc

pub def sq(x: Int64) -> Int64 = x * x

def main -> Int64
  assert sq(12) == 144
  puts "SQ_144_OK"
  0
end
"#;
    let art = build_x86_64("arch_67", src, true, &["--lto", "none"], &[]);
    assert_eq!(art.bin_stdout.as_deref().unwrap().trim(), "SQ_144_OK");
    assert!(art.obj_readelf_h.contains("ELF64"));
    assert!(art.obj_readelf_h.contains("little endian"));
    assert!(art.obj_readelf_h.contains("REL (Relocatable file)"));
    assert!(art.obj_readelf_h.contains("Advanced Micro Devices X86-64"));

    let bin_h = art.bin_readelf_h.as_deref().unwrap();
    assert!(bin_h.contains("ELF64"));
    assert!(bin_h.contains("Advanced Micro Devices X86-64"));
}

#[test]
fn arch_68_elf_header_arm64_machine_and_class() {
    let src = r#"
module ElfArm64Check
no_alloc

pub def cube(x: Int64) -> Int64 = x * x * x
"#;
    let arm = build_arm64("arch_68", src, &["--lto", "none"]);
    assert!(arm.readelf_h.contains("ELF64"));
    assert!(arm.readelf_h.contains("little endian"));
    assert!(arm.readelf_h.contains("REL (Relocatable file)"));
    assert!(arm.readelf_h.contains("AArch64"));
    assert!(arm.nm.contains("cube"));
}

#[test]
fn arch_69_arm64_scalar_arithmetic_and_abi_disasm() {
    let src = r#"
module Arm64ScalarAbi
no_alloc

pub def scalar_int_ops(a: Int64, b: Int64, c: Int64) -> Int64
  (a + b) * c - (a ^ b)
end

pub def scalar_fp_ops(x: Float64, y: Float64) -> Float64
  (x + y) * (x - y)
end
"#;
    let arm = build_arm64("arch_69", src, &["-O2", "--lto", "none"]);
    assert!(arm.readelf_h.contains("AArch64"));

    let int_dis = disasm_function_body(&arm.disasm, "scalar_int_ops");
    assert_contains_any(&int_dis, &["add"], "arm64 add");
    assert_contains_any(&int_dis, &["mul", "madd", "msub"], "arm64 mul");
    assert_contains_any(&int_dis, &["eor"], "arm64 eor");
    assert_contains_any(&int_dis, &["ret"], "arm64 ret");

    let fp_dis = disasm_function_body(&arm.disasm, "scalar_fp_ops");
    assert_contains_any(&fp_dis, &["fadd"], "arm64 fadd");
    assert_contains_any(&fp_dis, &["fsub"], "arm64 fsub");
    assert_contains_any(&fp_dis, &["fmul"], "arm64 fmul");
    assert_contains_any(&fp_dis, &["ret"], "arm64 ret");

    let frame_src = r#"
module Arm64Frame
no_alloc

extern_spec("ext")
  def ext_hook(x: Int64) -> Int64 as "ext_hook"
end

pub def call_two(x: Int64) -> Int64
  a = trusted(reason: "test extern call") do ext.ext_hook(x) end
  b = trusted(reason: "test extern call") do ext.ext_hook(a + 1) end
  a + b
end
"#;
    let arm_frame = build_arm64("arch_69_frame", frame_src, &["-O2", "--lto", "none"]);
    let frame_dis = disasm_function_body(&arm_frame.disasm, "call_two");
    assert_contains_any(&frame_dis, &["stp"], "arm64 stp prologue");
    assert_contains_any(&frame_dis, &["ldp"], "arm64 ldp epilogue");
    assert_contains_any(&frame_dis, &["bl"], "arm64 bl call");
    assert_contains_any(&frame_dis, &["ret"], "arm64 ret");
}

#[test]
fn arch_70_arm64_neon_simd_f32x4_f64x2_i32x4_u8x16_disasm() {
    let src = r#"
module Arm64NeonSimd
no_alloc

pub def neon_f32x4(a: f32x4, b: f32x4) -> f32x4
  (a + b) * (a - b)
end

pub def neon_f64x2(a: f64x2, b: f64x2) -> f64x2
  a + b
end

pub def neon_i32x4_min(a: i32x4, b: i32x4) -> i32x4
  a.min(b)
end

pub def neon_i32x4_max(a: i32x4, b: i32x4) -> i32x4
  a.max(b)
end

pub def neon_u8x16_add_xor(a: u8x16, b: u8x16) -> u8x16
  (a + b) ^ a
end
"#;
    let arm = build_arm64("arch_70", src, &["-O2", "--lto", "none"]);
    assert!(arm.readelf_h.contains("AArch64"));

    let f32_dis = disasm_function_body(&arm.disasm, "neon_f32x4");
    assert_contains_any(&f32_dis, &["fadd"], "NEON fadd.4s");
    assert_contains_any(&f32_dis, &["fsub"], "NEON fsub.4s");
    assert_contains_any(&f32_dis, &["fmul"], "NEON fmul.4s");
    assert_contains_any(&f32_dis, &[".4s"], "NEON 4s vector arrangement");

    let f64_dis = disasm_function_body(&arm.disasm, "neon_f64x2");
    assert_contains_any(&f64_dis, &["fadd"], "NEON fadd.2d");
    assert_contains_any(&f64_dis, &[".2d"], "NEON 2d vector arrangement");

    let min_dis = disasm_function_body(&arm.disasm, "neon_i32x4_min");
    let max_dis = disasm_function_body(&arm.disasm, "neon_i32x4_max");
    assert_contains_any(&min_dis, &["smin"], "NEON smin");
    assert_contains_any(&max_dis, &["smax"], "NEON smax");

    let u8_dis = disasm_function_body(&arm.disasm, "neon_u8x16_add_xor");
    assert_contains_any(&u8_dis, &[".16b"], "NEON 16b vector arrangement");
    assert_contains_any(&u8_dis, &["eor"], "NEON eor.16b");
}

#[test]
fn arch_71_arm64_neon_shuffle_tbl_and_dot_i8x16_disasm() {
    let src = r#"
module Arm64NeonTblDot
no_alloc

pub def arm_shuffle(tbl: u8x16, idx: u8x16) -> u8x16
  tbl.shuffle(idx)
end

pub def arm_qdot(a: i8x16, b: i8x16) -> Int32
  a.dot_i8x16(b)
end
"#;
    let arm = build_arm64("arch_71", src, &["-O2", "--lto", "none"]);
    assert!(arm.readelf_h.contains("AArch64"));
    assert!(arm.ir_unopt.contains("@llvm.aarch64.neon.tbl1.v16i8"));

    let shuf_dis = disasm_function_body(&arm.disasm, "arm_shuffle");
    assert_contains_any(&shuf_dis, &["tbl"], "ARM64 NEON tbl instruction");

    let dot_dis = disasm_function_body(&arm.disasm, "arm_qdot");
    assert_contains_any(
        &dot_dis,
        &["sdot", "smull", "saddlp", "addv"],
        "ARM64 NEON dot product instruction",
    );
}

#[test]
fn arch_72_arm64_neon_saturating_uqadd_sqadd_uqsub_sqsub_disasm() {
    let src = r#"
module Arm64NeonSat
no_alloc

pub def arm_u8_sadd(a: u8x16, b: u8x16) -> u8x16
  saturating do a + b end
end

pub def arm_u8_ssub(a: u8x16, b: u8x16) -> u8x16
  saturating do a - b end
end

pub def arm_i8_sadd(a: i8x16, b: i8x16) -> i8x16
  saturating do a + b end
end

pub def arm_i8_ssub(a: i8x16, b: i8x16) -> i8x16
  saturating do a - b end
end
"#;
    let arm = build_arm64("arch_72", src, &["-O2", "--lto", "none"]);
    assert!(arm.readelf_h.contains("AArch64"));
    assert_contains_any(
        &disasm_function_body(&arm.disasm, "arm_u8_sadd"),
        &["uqadd"],
        "ARM64 NEON uqadd",
    );
    assert_contains_any(
        &disasm_function_body(&arm.disasm, "arm_u8_ssub"),
        &["uqsub"],
        "ARM64 NEON uqsub",
    );
    assert_contains_any(
        &disasm_function_body(&arm.disasm, "arm_i8_sadd"),
        &["sqadd"],
        "ARM64 NEON sqadd",
    );
    assert_contains_any(
        &disasm_function_body(&arm.disasm, "arm_i8_ssub"),
        &["sqsub"],
        "ARM64 NEON sqsub",
    );
}

#[test]
fn arch_73_arm64_neon_fma_fmla_and_horizontal_reduce_disasm() {
    let src = r#"
module Arm64NeonFmaReduce
no_alloc

pub def arm_fma_f32x4(a: f32x4, b: f32x4, c: f32x4) -> f32x4
  a.fma(b, c)
end

pub def arm_sum_i32x4(a: i32x4) -> Int32
  a.sum
end

pub def arm_sum_f32x4(a: f32x4) -> Float32
  a.sum
end
"#;
    let arm = build_arm64("arch_73", src, &["-O2", "--lto", "none"]);
    assert_contains_any(
        &disasm_function_body(&arm.disasm, "arm_fma_f32x4"),
        &["fmla"],
        "ARM64 NEON fmla",
    );
    assert_contains_any(
        &disasm_function_body(&arm.disasm, "arm_sum_i32x4"),
        &["addv"],
        "ARM64 NEON addv horizontal sum",
    );
    assert_contains_any(
        &disasm_function_body(&arm.disasm, "arm_sum_f32x4"),
        &["faddp", "fadd"],
        "ARM64 NEON faddp/fadd horizontal float sum",
    );
}

#[test]
fn arch_74_x86_64_scalar_and_struct_codegen_disasm() {
    let src = r#"
module X86ScalarStruct
no_alloc

#[repr(C)]
struct Vec2
  x: Float64
  y: Float64
end

pub def x86_int_math(a: Int64, b: Int64) -> Int64
  (a * b) + (a - b)
end

pub def x86_vec2_dot(p: Vec2, q: Vec2) -> Float64
  p.x * q.x + p.y * q.y
end
"#;
    let x86 = build_x86_64("arch_74", src, false, &["-O2", "--lto", "none"], &[]);
    assert!(x86.obj_readelf_h.contains("Advanced Micro Devices X86-64"));
    assert!(x86.obj_nm.contains("x86_int_math"));
    assert!(x86.obj_nm.contains("x86_vec2_dot"));

    let int_dis = disasm_function_body(&x86.obj_disasm, "x86_int_math");
    assert_contains_any(&int_dis, &["imul"], "x86_64 imul");
    assert_contains_any(&int_dis, &["ret"], "x86_64 ret");

    let fp_dis = disasm_function_body(&x86.obj_disasm, "x86_vec2_dot");
    assert_contains_any(
        &fp_dis,
        &["mulsd", "vmulsd", "mulpd", "vmulpd"],
        "x86_64 mulsd/mulpd",
    );
    assert_contains_any(&fp_dis, &["addsd", "vaddsd", "haddpd"], "x86_64 addsd");
}

#[test]
fn arch_75_x86_64_opt_levels_o0_vs_o2_vs_o3() {
    let src = r#"
module X86OptLevels
no_alloc

def unused_dead_helper(x: Int64) -> Int64
  x * 7 + 13
end

pub def compute_sum(n: Int64) -> Int64
  acc = 0
  i = 1
  while i <= n
    acc += i
    i += 1
  end
  acc
end

def main -> Int64
  v = compute_sum(100)
  assert v == 5050
  puts "OPT_5050_OK"
  0
end
"#;
    let o0 = build_x86_64("arch_75_o0", src, true, &["-O0"], &["-O0"]);
    let o2 = build_x86_64("arch_75_o2", src, true, &["-O2"], &["-O2"]);
    let o3 = build_x86_64("arch_75_o3", src, true, &["-O3"], &["-O3"]);

    assert_eq!(o0.bin_stdout.as_deref().unwrap().trim(), "OPT_5050_OK");
    assert_eq!(o2.bin_stdout.as_deref().unwrap().trim(), "OPT_5050_OK");
    assert_eq!(o3.bin_stdout.as_deref().unwrap().trim(), "OPT_5050_OK");

    assert!(o0.ir_opt.contains("unused_dead_helper"));
    assert!(!o2.ir_opt.contains("unused_dead_helper"));
    assert!(!o3.ir_opt.contains("unused_dead_helper"));
    assert!(
        o2.ir_opt.lines().count() < o0.ir_opt.lines().count(),
        "expected -O2 IR to be smaller than -O0 IR"
    );
}

#[test]
fn arch_76_arm64_opt_levels_o0_o2_o3_and_custom_cpu() {
    let src = r#"
module Arm64OptTiers
no_alloc

pub def dot_loop(n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
    acc += i * 3 + 1
    i += 1
  end
  acc
end
"#;
    for (tag, flags) in [
        ("o0", vec!["-O0"]),
        ("o2", vec!["-O2"]),
        ("o3", vec!["-O3"]),
        ("a55", vec!["-O2", "--cpu", "cortex-a55"]),
    ] {
        let arm = build_arm64(&format!("arch_76_{tag}"), src, &flags);
        assert!(
            arm.readelf_h.contains("AArch64"),
            "expected AArch64 ELF header for {tag}"
        );
        assert!(
            arm.nm.contains("dot_loop"),
            "expected dot_loop symbol for {tag}"
        );
        assert!(
            arm.disasm.contains("ret"),
            "expected valid AArch64 disasm for {tag}"
        );
    }
}

#[test]
fn arch_77_arm64_baremetal_no_alloc_uart_ringbuf_zero_heap_symbols() {
    let src = r#"
module BareMetalUartArm64
no_alloc

import std.core.mmio

struct UartRing256
  data: FixedArray[UInt8, 256]
  head: Size
  len: Size
end

impl UartRing256
  pub def empty -> UartRing256
    UartRing256.new(data: FixedArray.filled(0_u8), head: 0_u64, len: 0_u64)
  end

  pub def push!(b: UInt8) -> Bool
    return false if @len == 256_u64
    tail = (@head + @len) & 255_u64
    @data[tail] = b
    @len += 1_u64
    true
  end

  pub def pop_or_zero! -> UInt8
    return 0_u8 if @len == 0_u64
    v = @data[@head]
    @head = (@head + 1_u64) & 255_u64
    @len -= 1_u64
    v
  end
end

const UART_FR_RXFE: UInt32 = 16_u32
const UART_FR_TXFF: UInt32 = 32_u32

pub def uart_rx_poll(mut rx: UartRing256, dr_ptr: RawPtr, fr_ptr: RawPtr) -> Size
  count: Size = 0_u64
  i = 0
  while i < 32
    fr = mmio.volatile_read_u32_ptr(fr_ptr)
    break if (fr & UART_FR_RXFE) != 0_u32
    byte = (mmio.volatile_read_u32_ptr(dr_ptr) & 0xFF_u32).to_u8
    if rx.push!(byte)
      count += 1_u64
    end
    i += 1
  end
  count
end

pub def uart_tx_drain(mut tx: UartRing256, dr_ptr: RawPtr, fr_ptr: RawPtr) -> Size
  sent: Size = 0_u64
  while tx.len > 0_u64
    fr = mmio.volatile_read_u32_ptr(fr_ptr)
    break if (fr & UART_FR_TXFF) != 0_u32
    b = tx.pop_or_zero!
    mmio.volatile_write_u32_ptr(dr_ptr, b.to_u32)
    sent += 1_u64
  end
  sent
end
"#;
    let arm = build_arm64("arch_77", src, &["-O2", "--lto", "none"]);
    assert!(arm.readelf_h.contains("ELF64"));
    assert!(arm.readelf_h.contains("AArch64"));
    assert!(arm.nm.contains("uart_rx_poll"));
    assert!(arm.nm.contains("uart_tx_drain"));
    assert_no_heap_symbols(&arm.nm, &arm.readelf_s, "arm64 bare-metal UART ringbuf");

    let rx_dis = disasm_function_body(&arm.disasm, "uart_rx_poll");
    let tx_dis = disasm_function_body(&arm.disasm, "uart_tx_drain");
    assert_contains_any(&rx_dis, &["ldr"], "arm64 UART MMIO ldr");
    assert_contains_any(&tx_dis, &["str"], "arm64 UART MMIO str");
    assert_contains_any(&tx_dis, &["ret"], "arm64 UART ret");
}

#[test]
fn arch_78_x86_64_baremetal_no_alloc_uart_ringbuf_zero_heap_symbols() {
    let src = r#"
module BareMetalUartX86
no_alloc

import std.core.mmio

struct UartRing64
  data: FixedArray[UInt8, 64]
  head: Size
  len: Size
end

impl UartRing64
  pub def push!(b: UInt8) -> Bool
    return false if @len == 64_u64
    tail = (@head + @len) & 63_u64
    @data[tail] = b
    @len += 1_u64
    true
  end

  pub def pop! -> UInt8
    return 0_u8 if @len == 0_u64
    v = @data[@head]
    @head = (@head + 1_u64) & 63_u64
    @len -= 1_u64
    v
  end
end

pub def x86_uart_pump(mut rb: UartRing64, dr: RawPtr, status: RawPtr) -> Size
  moved: Size = 0_u64
  st = mmio.volatile_read_u32_ptr(status)
  if (st & 1_u32) != 0_u32
    b = (mmio.volatile_read_u32_ptr(dr) & 0xFF_u32).to_u8
    if rb.push!(b)
      moved += 1_u64
    end
  end
  if rb.len > 0_u64 && (st & 2_u32) != 0_u32
    out_b = rb.pop!
    mmio.volatile_write_u32_ptr(dr, out_b.to_u32)
    moved += 1_u64
  end
  moved
end
"#;
    let x86 = build_x86_64("arch_78", src, false, &["-O2", "--lto", "none"], &[]);
    assert!(x86.obj_readelf_h.contains("ELF64"));
    assert!(x86.obj_readelf_h.contains("Advanced Micro Devices X86-64"));
    assert!(x86.obj_nm.contains("x86_uart_pump"));
    assert_no_heap_symbols(
        &x86.obj_nm,
        &x86.obj_readelf_s,
        "x86_64 bare-metal UART ringbuf",
    );
    assert!(x86.ir_opt.contains("load volatile i32"));
    assert!(x86.ir_opt.contains("store volatile i32"));
}

#[test]
fn arch_79_baremetal_no_alloc_packet_parser_crc32c_dual_arch_zero_heap() {
    let lib = r#"
module BareMetalPacketParser
no_alloc

#[repr(C)]
struct PacketSummary
  magic: UInt16
  payload_len: UInt16
  delim_mask: UInt64
  crc32c: UInt32
end

pub def hw_crc_block(seed: UInt32, q: UInt64) -> UInt32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u64(seed, q)
    when aarch64("crc")
      CryptoHw.crc32c_u64(seed, q)
    else
      CryptoHw.crc32c_u64(seed, q)
  end
end

pub def parse_packet_16(pkt: FixedArray[UInt8, 16]) -> PacketSummary
  magic: UInt16 = pkt[0].to_u16 | (pkt[1].to_u16 << 8_u16)
  plen: UInt16 = pkt[2].to_u16 | (pkt[3].to_u16 << 8_u16)
  v = u8x16.from_array(pkt)
  dmask = (v == 0x7E_u8).bitmask

  q0: UInt64 = pkt[0].to_u64 | (pkt[1].to_u64 << 8_u64) | (pkt[2].to_u64 << 16_u64) | (pkt[3].to_u64 << 24_u64)
  q1: UInt64 = pkt[4].to_u64 | (pkt[5].to_u64 << 8_u64) | (pkt[6].to_u64 << 16_u64) | (pkt[7].to_u64 << 24_u64)
  word = q0 | (q1 << 32_u64)
  crc = hw_crc_block(0xFFFFFFFF_u32, word) ^ 0xFFFFFFFF_u32
  PacketSummary.new(magic: magic, payload_len: plen, delim_mask: dmask, crc32c: crc)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  pkt: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  pkt[0] = 0x55_u8; pkt[1] = 0xAA_u8
  pkt[2] = 12_u8;   pkt[3] = 0_u8
  pkt[4] = 0x7E_u8
  pkt[15] = 0x7E_u8
  s = parse_packet_16(pkt)
  assert s.magic == 0xAA55_u16
  assert s.payload_len == 12_u16
  assert s.delim_mask == ((1_u64 << 4_u64) | (1_u64 << 15_u64))
  assert s.crc32c != 0_u32
  puts "PACKET_PARSER_OK"
  0
end
"#
    );
    let out = run_dm("arch_79_run", &main_src, &[]);
    assert_eq!(out.trim(), "PACKET_PARSER_OK");

    let x86 = build_x86_64("arch_79_x86", lib, false, &["-O2", "--lto", "none"], &[]);
    assert!(x86.obj_readelf_h.contains("Advanced Micro Devices X86-64"));
    assert_no_heap_symbols(&x86.obj_nm, &x86.obj_readelf_s, "x86_64 packet parser");
    assert_contains_any(&x86.obj_disasm, &["crc32q"], "x86_64 packet crc32q");
    assert_contains_any(
        &x86.obj_disasm,
        &["pmovmskb", "vpmovmskb"],
        "x86_64 packet pmovmskb",
    );

    let arm = build_arm64("arch_79_arm", lib, &["-O2", "--lto", "none"]);
    assert!(arm.readelf_h.contains("AArch64"));
    assert_no_heap_symbols(&arm.nm, &arm.readelf_s, "arm64 packet parser");
    assert_contains_any(&arm.disasm, &["crc32cx"], "arm64 packet crc32cx");
}

#[test]
fn arch_80_baremetal_no_alloc_stdlib_combo_dual_arch_zero_heap() {
    let lib = r#"
module BareMetalStdCombo
no_alloc

import std.core.mem
import std.core.mmio
import std.core.cpu
import std.core.simd
import std.core.checksum

pub def run_noalloc_pipeline(seed: UInt64) -> UInt64
  rb = RingBuf64.new
  _ = rb.push!((seed & 0xFF_u64).to_u8)
  _ = rb.push!(((seed >> 8_u64) & 0xFF_u64).to_u8)
  p0 = rb.pop_or_zero!.to_u64

  pool = FixedPool64.new
  s0 = pool.alloc!(42)
  pool_val = match s0
    when Some(idx) then pool.get(idx).unwrap_or(0)
    when None then 0
  end

  arena = BumpArena256.new
  _ = arena.alloc_aligned!(32_u64, 16_u64)
  _ = arena.write_byte!(0_u64, 9_u8)

  v = Vec4i32.from4(1_i32, 2_i32, 3_i32, 4_i32)
  b = cpu.backoff_next(4_u64, 64_u64)
  reg = MmioReg32.at(0x4000_0000_u64, 7_u32)
  p0 + pool_val.to_u64 + v.hsum.to_u64 + b + reg.read.to_u64 + checksum.adler_step(10_u64, 5_u64)
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  r = run_noalloc_pipeline(0x1234_u64)
  assert r == 134_u64
  puts "NOALLOC_STD_COMBO_OK"
  0
end
"#
    );
    let out = run_dm("arch_80_run", &main_src, &[]);
    assert_eq!(out.trim(), "NOALLOC_STD_COMBO_OK");

    let x86 = build_x86_64("arch_80_x86", lib, false, &["-O2", "--lto", "none"], &[]);
    assert_no_heap_symbols(&x86.obj_nm, &x86.obj_readelf_s, "x86_64 no_alloc stdlib");

    let arm = build_arm64("arch_80_arm", lib, &["-O2", "--lto", "none"]);
    assert!(arm.readelf_h.contains("AArch64"));
    assert_no_heap_symbols(&arm.nm, &arm.readelf_s, "arm64 no_alloc stdlib");
}

#[test]
fn arch_81_examples_04_baremetal_uart_ringbuf_parses_cleanly() {
    let out = Command::new(dm_bin())
        .current_dir(repo_root())
        .args(["parse", "examples/04_baremetal_uart_ringbuf.dm"])
        .output()
        .expect("run dm parse on 04_baremetal_uart_ringbuf.dm");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "dm parse examples/04_baremetal_uart_ringbuf.dm failed:\n{stdout}\n{stderr}"
    );
    assert!(stdout.contains("module=BareMetalUart"));
    assert!(stdout.contains("[no_alloc]"));
}

#[test]
fn arch_82_cross_target_triples_and_datalayouts_in_ir() {
    let src = r#"
module TripleCheck
no_alloc

pub def id(x: Int64) -> Int64 = x
"#;
    let x86 = build_x86_64("arch_82_x86", src, false, &[], &[]);
    assert!(
        x86.ir_unopt
            .contains("target triple = \"x86_64-pc-linux-gnu\"")
    );

    let arm = build_arm64("arch_82_arm", src, &[]);
    assert!(
        arm.ir_unopt
            .contains("target triple = \"aarch64-unknown-linux-gnu\"")
    );

    let dir = TestDir::new("arch_82_darwin");
    let dm_path = dir.write_dm("prog.dm", src);
    let ll_path = dir.file("darwin.ll");
    let obj_path = dir.file("darwin.o");
    let out = Command::new(dm_bin())
        .current_dir(repo_root())
        .args([
            "build",
            "--target",
            "aarch64-apple-darwin",
            "--emit-llvm-unopt",
            ll_path.to_str().unwrap(),
            "-o",
            obj_path.to_str().unwrap(),
            dm_path.to_str().unwrap(),
        ])
        .output()
        .expect("dm build aarch64-apple-darwin");
    assert!(
        out.status.success(),
        "aarch64-apple-darwin build failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let darwin_ir = std::fs::read_to_string(&ll_path).expect("read darwin IR");
    assert!(
        darwin_ir.contains("target triple = \"aarch64-apple-darwin\""),
        "expected darwin triple:\n{}",
        darwin_ir.lines().take(10).collect::<Vec<_>>().join("\n")
    );
    assert!(std::fs::metadata(&obj_path).unwrap().len() > 0);
}

#[test]
fn arch_83_custom_features_flag_avx2_fma_and_arm64_neon_crc_dotprod() {
    let src = r#"
module CustomFeaturesTest
no_alloc

pub def fma_vec(a: f32x8, b: f32x8, c: f32x8) -> f32x8
  a.fma(b, c)
end

pub def qdot_vec(a: i8x16, b: i8x16) -> Int32
  a.dot_i8x16(b)
end
"#;
    let x86 = build_x86_64(
        "arch_83_x86",
        src,
        false,
        &["-O2", "--features", "+avx2,+fma", "--lto", "none"],
        &["-mattr=+avx2,+fma"],
    );
    assert_contains_any(
        &disasm_function_body(&x86.obj_disasm, "fma_vec"),
        &["vfmadd"],
        "x86_64 --features +avx2,+fma",
    );

    let arm = build_arm64(
        "arch_83_arm",
        src,
        &["-O2", "--features", "+neon,+crc,+dotprod", "--lto", "none"],
    );
    assert!(arm.readelf_h.contains("AArch64"));
    assert_contains_any(
        &disasm_function_body(&arm.disasm, "fma_vec"),
        &["fmla"],
        "arm64 NEON fmla",
    );
    assert_contains_any(
        &disasm_function_body(&arm.disasm, "qdot_vec"),
        &["sdot", "smull", "addv"],
        "arm64 dotprod",
    );
}

#[test]
fn arch_84_emit_bc_and_direct_llc_dual_target_obj_roundtrip() {
    let src = r#"
module BcLlcRoundtrip
no_alloc

pub def vec_add_f32x4(a: f32x4, b: f32x4) -> f32x4
  a + b
end
"#;
    let dir = TestDir::new("arch_84");
    let dm_path = dir.write_dm("prog.dm", src);
    let arm_bc = dir.file("arm64.bc");
    let arm_obj = dir.file("arm64_from_dm.o");

    let out_arm = Command::new(dm_bin())
        .current_dir(repo_root())
        .args([
            "build",
            "--target",
            "arm64",
            "-O2",
            "--lto",
            "none",
            "--emit-bc",
            arm_bc.to_str().unwrap(),
            "-o",
            arm_obj.to_str().unwrap(),
            dm_path.to_str().unwrap(),
        ])
        .output()
        .expect("dm build arm64 emit-bc");
    assert!(
        out_arm.status.success(),
        "dm build arm64 --emit-bc failed:\n{}",
        String::from_utf8_lossy(&out_arm.stderr)
    );
    assert!(arm_bc.is_file() && std::fs::metadata(&arm_bc).unwrap().len() > 0);

    // Compile emitted ARM64 `.bc` directly via `llc -mtriple=aarch64-unknown-linux-gnu -filetype=obj`
    let llc_arm_obj = dir.file("from_bc_arm64.o");
    let _ = run_tool_stdout(
        "llc",
        &[
            "-mtriple=aarch64-unknown-linux-gnu",
            "-filetype=obj",
            "-O2",
            arm_bc.to_str().unwrap(),
            "-o",
            llc_arm_obj.to_str().unwrap(),
        ],
    );
    let h_arm = readelf_header(&llc_arm_obj);
    assert!(h_arm.contains("ELF64") && h_arm.contains("AArch64"));
    let dis_arm = objdump_disasm(&llc_arm_obj);
    assert_contains_any(&dis_arm, &["fadd"], "llc bc->arm64 fadd");

    // Emit x86_64 `.ll` + `.bc` and compile directly via `llc -mtriple=x86_64-pc-linux-gnu -filetype=obj`
    let x86_ll = dir.file("x86.ll");
    let x86_s = dir.file("x86.s");
    let out_x86 = Command::new(dm_bin())
        .current_dir(repo_root())
        .args([
            "build",
            "--target",
            "x86_64",
            "-O2",
            "--lto",
            "none",
            "--emit-llvm",
            x86_ll.to_str().unwrap(),
            "--emit-asm",
            x86_s.to_str().unwrap(),
            dm_path.to_str().unwrap(),
        ])
        .output()
        .expect("dm build x86_64 emit-llvm");
    assert!(
        out_x86.status.success(),
        "dm build x86_64 --emit-llvm failed:\n{}",
        String::from_utf8_lossy(&out_x86.stderr)
    );
    let llc_x86_obj = dir.file("from_ll_x86.o");
    let _ = run_tool_stdout(
        "llc",
        &[
            "-mtriple=x86_64-pc-linux-gnu",
            "-filetype=obj",
            "-O2",
            x86_ll.to_str().unwrap(),
            "-o",
            llc_x86_obj.to_str().unwrap(),
        ],
    );
    let h_x86 = readelf_header(&llc_x86_obj);
    assert!(h_x86.contains("ELF64") && h_x86.contains("Advanced Micro Devices X86-64"));
    let dis_x86 = objdump_disasm(&llc_x86_obj);
    assert_contains_any(&dis_x86, &["addps", "vaddps"], "llc ll->x86_64 addps");
}

#[test]
fn arch_85_dual_arch_full_simd_crypto_mmio_atomic_no_alloc_integration() {
    let lib = r#"
module FullHardwareStack
no_alloc

import std.core.cpu
import std.core.mem
import std.core.mmio

#[multiversion("x86_64:avx2,fma", "x86_64:sse4.2", "aarch64:neon")]
pub def mv_sat_mask(a: u8x16, b: u8x16) -> UInt64
  s = saturating do
    a + b
  end
  (s == 255_u8).bitmask
end

pub def hw_full_kernel(mmio_p: RawPtr, nt_p: RawPtr, atomic_p: RawPtr, seed: UInt32, word: UInt64) -> UInt32
  cpu.spin_hint
  mem.prefetch_read(mmio_p, 3)
  mmio.volatile_write_u32_ptr(mmio_p, seed)
  echo = mmio.volatile_read_u32_ptr(mmio_p)
  mem.stream_store_u64!(nt_p, word)
  prev = Atomic.fetch_add_i64(atomic_p, 1)
  _ = cpu.cycles
  mixed = echo ^ prev.to_u32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u64(mixed, word)
    when aarch64("crc")
      CryptoHw.crc32c_u64(mixed, word)
    else
      CryptoHw.crc32c_u64(mixed, word)
  end
end
"#;
    let main_src = format!(
        "{lib}\n{}",
        r#"
def main -> Int64
  assert mv_sat_mask(u8x16.splat(200_u8), u8x16.splat(100_u8)) == 0xFFFF_u64
  reg: UInt32 = 0_u32
  nt: UInt64 = 0_u64
  ctr: Int64 = 10
  crc = hw_full_kernel(
    Mem.addr_of(mut reg),
    Mem.addr_of(mut nt),
    Mem.addr_of(mut ctr),
    0xFFFFFFFF_u32,
    0x3837363534333231_u64
  )
  assert reg == 0xFFFFFFFF_u32
  assert nt == 0x3837363534333231_u64
  assert ctr == 11
  assert crc != 0_u32
  puts "FULL_HW_STACK_OK"
  0
end
"#
    );
    let out = run_dm("arch_85_run", &main_src, &[]);
    assert_eq!(out.trim(), "FULL_HW_STACK_OK");

    // 1. x86_64 ELF object: header, zero heap symbols, and full hardware instruction set
    let x86 = build_x86_64("arch_85_x86", lib, false, &["-O2", "--lto", "none"], &[]);
    assert!(x86.obj_readelf_h.contains("ELF64"));
    assert!(x86.obj_readelf_h.contains("Advanced Micro Devices X86-64"));
    assert_no_heap_symbols(&x86.obj_nm, &x86.obj_readelf_s, "x86_64 full hw stack");
    for instr in [
        "paddusb",
        "pmovmskb",
        "pause",
        "prefetcht0",
        "movnti",
        "rdtsc",
        "crc32q",
        "xadd",
    ] {
        assert_contains_any(&x86.obj_disasm, &[instr], &format!("x86_64 {instr}"));
    }

    // 2. arm64 ELF object: header, zero heap symbols, and full AArch64 hardware instruction set
    let arm = build_arm64("arch_85_arm", lib, &["-O2", "--lto", "none"]);
    assert!(arm.readelf_h.contains("ELF64") && arm.readelf_h.contains("AArch64"));
    assert_no_heap_symbols(&arm.nm, &arm.readelf_s, "arm64 full hw stack");
    for instr in ["uqadd", "yield", "prfm", "cntvct_el0", "crc32cx", "ldaddal"] {
        assert_contains_any(&arm.disasm, &[instr], &format!("arm64 {instr}"));
    }
}

#[test]
fn simd_86_regression_unannotated_dispatch_cpu_simd_and_assert_expr() {
    // Regression for #21.1 (unannotated `res = dispatch cpu` returning SIMD method) and
    // #21.2 (`assert (a == b).bitmask == 15_u64` command-call parsing + SimdVec assert type error).
    let ok_src = r#"
module SimdRegression21
no_alloc

import std.core.simd

def unannotated_dispatch_shuffle(a: u8x16, idx: u8x16) -> u8x16
  res = dispatch cpu
    when x86_64("ssse3")
      a.shuffle(idx)
    when aarch64("neon")
      a.shuffle(idx)
    else
      a.shuffle(idx)
  end
  res
end

def main -> Int64
  lut = Vec16u8.zero
  lut.set!(0_u64, 11_u8)
  lut.set!(1_u64, 22_u8)
  lut.set!(2_u64, 33_u8)
  idx = Vec16u8.splat(0x80_u8)
  idx.set!(0_u64, 2_u8)
  idx.set!(1_u64, 0_u8)
  sh = lut.shuffle(idx)
  assert sh.get(0_u64) == 33_u8 && sh.get(1_u64) == 11_u8 && sh.get(2_u64) == 0_u8

  raw_sh = unannotated_dispatch_shuffle(u8x16.from_array(lut.lanes), u8x16.from_array(idx.lanes))
  assert raw_sh[0] == 33_u8 && raw_sh[1] == 11_u8 && raw_sh[2] == 0_u8

  a = i32x4.splat(7_i32)
  b = i32x4.splat(7_i32)
  assert (a == b).bitmask == 15_u64
  puts "REGRESSION_21_OK"
  0
end
"#;
    let out = run_dm("simd_86_ok", ok_src, &[]);
    assert_eq!(out.trim(), "REGRESSION_21_OK");

    // Passing a SimdVec mask directly to `assert(...)` must be rejected cleanly by `dm check`
    let bad_src = r#"
module BadSimdAssert
no_alloc

def main -> Int64
  a = i32x4.splat(1_i32)
  b = i32x4.splat(1_i32)
  assert(a == b)
  0
end
"#;
    let dir = TestDir::new("simd_86_bad");
    let bad_path = dir.write_dm("bad.dm", bad_src);
    let chk = Command::new(dm_bin())
        .current_dir(repo_root())
        .args(["check", bad_path.to_str().unwrap()])
        .output()
        .expect("run dm check on bad simd assert");
    assert!(
        !chk.status.success(),
        "expected `dm check` to reject `assert(a == b)` on SimdVec mask"
    );
}
