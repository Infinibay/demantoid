//! Wave 2 deep test suite covering:
//! (A) Systematic strict typechecker matrix audit across operators, comparisons,
//!     conditions, branch/collection homogeneity, compound assignments, closures,
//!     generics/traits, MVS aliasing/uses/views, and `no_alloc` boundaries;
//! (B) Deep `demantoid-verify` solver & contract stress tests (multi-variable LIA,
//!     GMI divisibility, bilinear/nonlinear bounds, 64/128-bit boundaries,
//!     multi-method state machines, nested struct invariants, multi-index McCarthy ROW,
//!     nested `forall`, `DivSafe`, `spec def` + `proof`, bitwise compositions, coupled
//!     loops, recursion, ADT pipelines, const-generics) — paired with adversarial
//!     negative mutations proving soundness.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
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

struct TempFile(PathBuf);

impl TempFile {
    fn new(tag: &str, ext: &str) -> Self {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("dm_sts_{tag}_{pid}_{seq}.{ext}"));
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn as_str(&self) -> &str {
        self.0.to_str().expect("temp path must be valid UTF-8")
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn write_dm(tag: &str, src: &str) -> TempFile {
    let f = TempFile::new(tag, "dm");
    std::fs::write(f.path(), src).expect("write temp .dm file");
    f
}

fn run_dm(args: &[&str]) -> Output {
    Command::new(dm_bin())
        .current_dir(repo_root())
        .args(args)
        .output()
        .expect("execute dm CLI")
}

fn assert_no_ice(out: &Output, ctx: &str) {
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("panicked at")
            && !stderr.contains("RUST_BACKTRACE")
            && out.status.code() != Some(101),
        "{ctx}: compiler panicked / ICEd (exit {:?}):\n{stderr}",
        out.status.code()
    );
}

fn parse_theorem_counts(stdout: &str) -> Option<(usize, usize)> {
    let idx = stdout.find("theorems=")?;
    let rest = &stdout[idx + "theorems=".len()..];
    let end = rest.find(',').unwrap_or(rest.len());
    let (proved, generated) = rest[..end].split_once('/')?;
    Some((proved.trim().parse().ok()?, generated.trim().parse().ok()?))
}

fn assert_check_ok(tag: &str, src: &str) {
    let f = write_dm(tag, src);
    let out = run_dm(&["check", f.as_str()]);
    assert_no_ice(&out, tag);
    assert!(
        out.status.success(),
        "[{tag}] expected dm check OK, but failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn assert_check_fail_any(tag: &str, src: &str, expected_any: &[&str]) {
    let f = write_dm(tag, src);
    let out = run_dm(&["check", f.as_str()]);
    assert_no_ice(&out, tag);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "[{tag}] dm check MUST reject invalid program, but succeeded:\n{src}"
    );
    assert!(
        expected_any.iter().any(|sub| stderr.contains(sub)),
        "[{tag}] expected one of {expected_any:?} in stderr:\n{stderr}"
    );
}

fn assert_verify_pass(tag: &str, src: &str, min_theorems: usize) {
    let f = write_dm(tag, src);
    let out = run_dm(&["verify", f.as_str()]);
    assert_no_ice(&out, tag);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "[{tag}] dm verify failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout.contains("verifier=PASS"),
        "[{tag}] expected verifier=PASS:\n{stdout}"
    );
    let (proved, generated) = parse_theorem_counts(&stdout)
        .unwrap_or_else(|| panic!("[{tag}] could not parse theorems:\n{stdout}"));
    assert!(
        proved == generated && proved >= min_theorems,
        "[{tag}] expected >= {min_theorems} proved theorems, got {proved}/{generated}"
    );
}

fn assert_verify_and_run_pass(tag: &str, src: &str, min_theorems: usize, expected_stdout: &str) {
    let f = write_dm(tag, src);
    let v_out = run_dm(&["verify", f.as_str()]);
    assert_no_ice(&v_out, tag);
    let v_stdout = String::from_utf8_lossy(&v_out.stdout);
    let v_stderr = String::from_utf8_lossy(&v_out.stderr);
    assert!(
        v_out.status.success(),
        "[{tag}] dm verify failed:\nstdout:\n{v_stdout}\nstderr:\n{v_stderr}"
    );
    assert!(
        v_stdout.contains("verifier=PASS"),
        "[{tag}] expected verifier=PASS:\n{v_stdout}"
    );
    let (proved, generated) = parse_theorem_counts(&v_stdout)
        .unwrap_or_else(|| panic!("[{tag}] could not parse theorems:\n{v_stdout}"));
    assert!(
        proved == generated && proved >= min_theorems,
        "[{tag}] expected >= {min_theorems} proved theorems, got {proved}/{generated}"
    );

    let r_out = run_dm(&["run", "--verified", f.as_str()]);
    assert_no_ice(&r_out, tag);
    let r_stdout = String::from_utf8_lossy(&r_out.stdout);
    let r_stderr = String::from_utf8_lossy(&r_out.stderr);
    assert!(
        r_out.status.success(),
        "[{tag}] dm run --verified failed:\nstdout:\n{r_stdout}\nstderr:\n{r_stderr}"
    );
    assert_eq!(
        r_stdout.trim(),
        expected_stdout.trim(),
        "[{tag}] unexpected runtime output"
    );
}

fn assert_verify_fail(tag: &str, src: &str, expected_substr: Option<&str>) {
    let f = write_dm(tag, src);

    // Ensure valid syntax & types so failure is genuinely from `dm verify`
    let c_out = run_dm(&["check", f.as_str()]);
    assert_no_ice(&c_out, tag);
    assert!(
        c_out.status.success(),
        "[{tag}] adversarial verify test MUST pass dm check first, but failed:\n{}",
        String::from_utf8_lossy(&c_out.stderr)
    );

    let v_out = run_dm(&["verify", f.as_str()]);
    assert_no_ice(&v_out, tag);
    let v_stdout = String::from_utf8_lossy(&v_out.stdout);
    let v_stderr = String::from_utf8_lossy(&v_out.stderr);
    assert!(
        !v_out.status.success(),
        "[{tag}] dm verify MUST reject broken contract, but PASSED:\n{v_stdout}"
    );
    assert!(!v_stderr.trim().is_empty(), "[{tag}] empty stderr");
    if let Some(sub) = expected_substr {
        assert!(
            v_stderr.contains(sub),
            "[{tag}] expected `{sub}` in verifier stderr:\n{v_stderr}"
        );
    }
}

// ============================================================================
// PART A: Systematic Strict Typechecker Matrix Audit
// ============================================================================

#[test]
fn strict_cmp_eq_ne_int_vs_str_bool_float_struct() {
    let cases = [
        ("eq_i_str", "module M\ndef f -> Bool = 0 == \"0\"\n"),
        ("ne_i_str", "module M\ndef f -> Bool = 1 != \"1\"\n"),
        ("eq_i_bool", "module M\ndef f -> Bool = 0 == false\n"),
        ("ne_bool_i", "module M\ndef f -> Bool = true != 1\n"),
        ("eq_i_f64", "module M\ndef f -> Bool = 1 == 1.0\n"),
        ("ne_f64_i", "module M\ndef f -> Bool = 2.5 != 2\n"),
        ("eq_bool_str", "module M\ndef f -> Bool = true == \"true\"\n"),
        (
            "eq_i_struct",
            "module M\nstruct S\n  v: Int64\nend\ndef f(s: S) -> Bool = 0 == s\n",
        ),
        (
            "eq_i_enum",
            "module M\nenum E = A | B\ndef f(e: E) -> Bool = 0 == e\n",
        ),
        (
            "eq_i_tuple",
            "module M\ndef f -> Bool = 1 == (1, 2)\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["cannot compare", "type mismatch"]);
    }
}

#[test]
fn strict_cmp_ordering_lt_le_gt_ge_mismatched_types() {
    let cases = [
        ("lt_i_str", "module M\ndef f -> Bool = 1 < \"2\"\n"),
        ("le_str_i", "module M\ndef f -> Bool = \"1\" <= 2\n"),
        ("gt_i_bool", "module M\ndef f -> Bool = 1 > false\n"),
        ("ge_bool_str", "module M\ndef f -> Bool = true >= \"a\"\n"),
        ("lt_i_f64", "module M\ndef f -> Bool = 1 < 1.5\n"),
        ("gt_f64_i", "module M\ndef f -> Bool = 2.5 > 2\n"),
        (
            "le_struct_i",
            "module M\nstruct P\n  x: Int64\nend\ndef f(p: P) -> Bool = p <= 10\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["cannot compare", "type mismatch"]);
    }
}

#[test]
fn strict_cmp_simd_mismatched_lanes_and_element_kinds() {
    let cases = [
        (
            "simd_lanes",
            "module M\ndef f(a: i32x4, b: i32x8) -> Bool\n  _ = a == b\n  true\nend\n",
        ),
        (
            "simd_elem_kind",
            "module M\ndef f(a: f32x4, b: i32x4) -> Bool\n  _ = a == b\n  true\nend\n",
        ),
        (
            "simd_i_vs_flt",
            "module M\ndef f(a: i32x4) -> Bool\n  _ = a == 1.5\n  true\nend\n",
        ),
        (
            "simd_f_vs_int",
            "module M\ndef f(a: f32x4) -> Bool\n  _ = a < 1\n  true\nend\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["cannot compare", "type mismatch"]);
    }
}

#[test]
fn strict_cmp_valid_exact_types_accepted() {
    let src = r##"
module StrictCmpValid

def check_all(
  a: Int64,
  b: UInt64,
  f1: Float64,
  f2: Float64,
  s1: String,
  s2: StrView,
  opt: Option[Int64],
  p: RawPtr,
  v: u8x16
) -> Bool
  c1 = a == 0 && b < 10_u64 && a < b
  c2 = f1 <= f2 && f1 != 0.0
  c3 = s1 == s2 && s2 == "abc"
  c4 = opt == nil && opt != None
  c5 = p == Ffi.null
  _m = v == 34_u8
  c1 && c2 && c3 && c4 && c5
end
"##;
    assert_check_ok("strict_cmp_valid", src);
}

#[test]
fn strict_branch_if_elsif_else_homogeneity() {
    let cases = [
        (
            "if_i_str",
            "module M\ndef f(c: Bool) -> Int64\n  if c then 1 else \"a\" end\nend\n",
        ),
        (
            "elsif_bool",
            "module M\ndef f(c1: Bool, c2: Bool) -> Int64\n  if c1\n    1\n  elsif c2\n    true\n  else\n    2\n  end\nend\n",
        ),
        (
            "if_let_mismatch",
            "module M\ndef f(c: Bool)\n  _v = if c then 1.0 else false end\nend\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["type mismatch", "cannot apply"]);
    }
}

#[test]
fn strict_branch_ternary_homogeneity() {
    let cases = [
        ("tern_i_str", "module M\ndef f(c: Bool) -> Int64 = c ? 1 : \"a\"\n"),
        ("tern_bool_i", "module M\ndef f(c: Bool) -> Bool = c ? true : 0\n"),
        ("tern_str_f64", "module M\ndef f(c: Bool)\n  _x = c ? \"hi\" : 3.14\nend\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["type mismatch", "cannot apply"]);
    }
}

#[test]
fn strict_branch_match_arm_homogeneity() {
    let cases = [
        (
            "match_ret",
            "module M\ndef f(x: Int64) -> Int64\n  match x\n  when 0 then 1\n  when _ then \"a\"\n  end\nend\n",
        ),
        (
            "match_let",
            "module M\ndef f(x: Int64)\n  _v = match x\n  when 0 then true\n  when _ then 42\n  end\nend\n",
        ),
        (
            "match_opt_arm",
            "module M\ndef f(o: Option[Int64])\n  _v = match o\n  when Some(n) then n\n  when None then \"none\"\n  end\nend\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["type mismatch", "cannot apply"]);
    }
}

#[test]
fn strict_collection_heterogeneous_array_literals() {
    let cases = [
        ("arr_i_str", "module M\ndef f\n  _a = [1, \"two\"]\nend\n"),
        ("arr_bool_i", "module M\ndef f\n  _a = [true, 1]\nend\n"),
        ("arr_str_f64", "module M\ndef f\n  _a = [\"a\", 1.5]\nend\n"),
        ("arr_typed", "module M\ndef f\n  _a: Array[Int64] = [1, 2, true]\nend\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["type mismatch", "cannot apply"]);
    }
}

#[test]
fn strict_collection_map_literal_and_spread_type_errors() {
    let cases = [
        (
            "map_val_ty",
            "module M\ndef f\n  _m: Map[String, Int64] = { \"a\" => true }\nend\n",
            "type mismatch",
        ),
        (
            "spread_int",
            "module M\ndef f\n  _a = [...42]\nend\n",
            "cannot spread non-array",
        ),
        (
            "spread_str",
            "module M\ndef f\n  s = \"abc\"\n  _a = [...s]\nend\n",
            "cannot spread non-array",
        ),
    ];
    for (tag, src, sub) in cases {
        assert_check_fail_any(tag, src, &[sub]);
    }
}

#[test]
fn strict_coalesce_fallback_and_coalesce_assign_mismatches() {
    let cases = [
        (
            "coal_i_str",
            "module M\ndef f(o: Option[Int64]) -> Int64 = o ?? \"str\"\n",
            "type mismatch in `??`",
        ),
        (
            "coal_bool_i",
            "module M\ndef f(o: Option[Bool]) -> Bool = o ?? 0\n",
            "type mismatch in `??`",
        ),
        (
            "coal_assign_non_opt",
            "module M\ndef f\n  x: Int64 = 1\n  x ??= 2\nend\n",
            "Option[T]",
        ),
        (
            "coal_assign_bad_ty",
            "module M\ndef f\n  x: Option[Int64] = None\n  x ??= \"bad\"\nend\n",
            "type mismatch in `??=`",
        ),
    ];
    for (tag, src, sub) in cases {
        assert_check_fail_any(tag, src, &[sub]);
    }
}

#[test]
fn strict_compound_assign_type_mismatch_matrix() {
    let cases = [
        ("ca_i_str", "module M\ndef f\n  x: Int64 = 1\n  x += \"1\"\nend\n"),
        ("ca_i_bool", "module M\ndef f\n  x: Int64 = 1\n  x -= true\nend\n"),
        ("ca_mul_str", "module M\ndef f\n  x: Int64 = 1\n  x *= \"2\"\nend\n"),
        ("ca_div_bool", "module M\ndef f\n  x: Int64 = 1\n  x /= false\nend\n"),
        ("ca_str_i", "module M\ndef f\n  s: String = \"a\"\n  s += 1\nend\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["type mismatch", "cannot apply"]);
    }
}

#[test]
fn strict_early_return_and_tail_return_mismatches() {
    let cases = [
        (
            "ret_if",
            "module M\ndef f(c: Bool) -> Int64\n  return \"bad\" if c\n  1\nend\n",
            "return type mismatch",
        ),
        (
            "ret_unless",
            "module M\ndef f(c: Bool) -> Int64\n  return true unless c\n  1\nend\n",
            "return type mismatch",
        ),
        (
            "ret_loop",
            "module M\ndef f(n: Int64) -> Int64\n  i = 0\n  while i < n\n    return \"oops\"\n  end\n  0\nend\n",
            "return type mismatch",
        ),
        (
            "ret_bare",
            "module M\ndef f -> Int64\n  return\nend\n",
            "missing return value",
        ),
    ];
    for (tag, src, sub) in cases {
        assert_check_fail_any(tag, src, &[sub]);
    }
}

#[test]
fn strict_lambda_and_fn_ptr_param_ret_arity_mismatches() {
    let cases = [
        (
            "lam_ret",
            "module M\ndef apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64 = f(x)\ndef main -> Int64 = apply(|x| \"bad\", 5)\n",
            "type mismatch",
        ),
        (
            "lam_arity",
            "module M\ndef apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64 = f(x)\ndef main -> Int64 = apply(|x, y| x + y, 5)\n",
            "type mismatch",
        ),
        (
            "fn_param",
            "module M\ndef apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64 = f(x)\ndef g(s: StrView) -> Int64 = s.size.to_i64\ndef main -> Int64 = apply(g, 5)\n",
            "type mismatch",
        ),
        (
            "lam_capture",
            "module M\ndef apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64 = f(x)\ndef main -> Int64\n  k = 7\n  apply(|x| x + k, 5)\nend\n",
            "cannot capture local variable",
        ),
    ];
    for (tag, src, sub) in cases {
        assert_check_fail_any(tag, src, &[sub]);
    }
}

#[test]
fn strict_generic_instantiation_and_trait_bound_mismatches() {
    let cases = [
        (
            "gen_unify",
            "module M\ndef same[T](a: T, b: T) -> T = a\ndef main\n  _ = same(1, \"two\")\nend\n",
            "type mismatch",
        ),
        (
            "gen_ret",
            "module M\ndef id[T](x: T) -> T = x\ndef main\n  _b: Bool = id(42)\nend\n",
            "type mismatch",
        ),
        (
            "trait_bound",
            "module M\ntrait Show\n  def show -> String\nend\nstruct Plain\n  v: Int64\nend\ndef fmt[T: Show](x: T) -> String = x.show\ndef main -> String = fmt(Plain.new(v: 1))\n",
            "does not satisfy trait bound",
        ),
        (
            "delegate_unknown",
            "module M\nstruct W\n  x: Int64\nend\nimpl W\n  delegate :foo to: @missing\nend\n",
            "unknown field `@missing`",
        ),
    ];
    for (tag, src, sub) in cases {
        assert_check_fail_any(tag, src, &[sub]);
    }
}

#[test]
fn strict_struct_ctor_with_update_and_destructure_mismatches() {
    let cases = [
        (
            "ctor_ty",
            "module M\nstruct C\n  n: Int64\nend\ndef main\n  _ = C.new(n: \"bad\")\nend\n",
            "type mismatch for field `n`",
        ),
        (
            "with_ty",
            "module M\nstruct C\n  n: Int64\nend\ndef f(c: C) -> C = c with { n: false }\n",
            "type mismatch",
        ),
        (
            "destr_non_struct",
            "module M\ndef f\n  { a } = 42\nend\n",
            "cannot destructure struct fields",
        ),
        (
            "tuple_arity",
            "module M\ndef f\n  a, b = (1, 2, 3)\nend\n",
            "tuple assignment arity mismatch",
        ),
    ];
    for (tag, src, sub) in cases {
        assert_check_fail_any(tag, src, &[sub]);
    }
}

#[test]
fn strict_pattern_or_binding_and_variant_errors() {
    let cases = [
        (
            "or_bind",
            "module M\ndef f(o: Option[Int64]) -> Int64\n  match o\n  when Some(x), None then 1\n  when _ then 0\n  end\nend\n",
            "same set of variables",
        ),
        (
            "wrong_enum_pat",
            "module M\nenum A = X | Y\nenum B = P | Q\ndef f(a: A) -> Int64\n  match a\n  when B::P then 1\n  when _ then 0\n  end\nend\n",
            "does not match scrutinee enum",
        ),
        (
            "range_pat_str",
            "module M\ndef f(x: Int64) -> Int64\n  match x\n  when \"a\"..\"z\" then 1\n  when _ then 0\n  end\nend\n",
            "range pattern start must be numeric or Char",
        ),
        (
            "variant_arity",
            "module M\nenum Msg = Num(Int64) | Empty\ndef f(m: Msg) -> Int64\n  match m\n  when Msg::Num(a, b) then a + b\n  when Msg::Empty then 0\n  end\nend\n",
            "expects 1 field(s), found 2",
        ),
    ];
    for (tag, src, sub) in cases {
        assert_check_fail_any(tag, src, &[sub]);
    }
}

#[test]
fn strict_mvs_nested_field_aliasing_and_borrow_conflict() {
    let cases = [
        (
            "mut_and_borrow",
            "module M\nstruct S\n  v: Int64\nend\ndef f(mut a: S, b: S) -> Int64 = a.v + b.v\ndef main -> Int64\n  s = S.new(v: 1)\n  f(mut s, s)\nend\n",
            "MVS rule",
        ),
        (
            "mut_and_take",
            "module M\nstruct S\n  v: Int64\nend\ndef f(mut a: S, take b: S) -> Int64 = a.v + b.v\ndef main -> Int64\n  s = S.new(v: 1)\n  f(mut s, take s)\nend\n",
            "MVS rule",
        ),
        (
            "borrow_and_take",
            "module M\nstruct S\n  v: Int64\nend\ndef f(a: S, take b: S) -> Int64 = a.v + b.v\ndef main -> Int64\n  s = S.new(v: 1)\n  f(s, take s)\nend\n",
            "MVS rule",
        ),
        (
            "nested_field_alias",
            "module M\nstruct Inner\n  x: Int64\nend\nstruct Outer\n  inner: Inner\nend\ndef bump!(mut a: Inner, mut b: Inner)\n  a.x += b.x\nend\ndef main\n  o = Outer.new(inner: Inner.new(x: 1))\n  bump!(mut o.inner, mut o.inner)\nend\n",
            "mutable aliasing",
        ),
    ];
    for (tag, src, sub) in cases {
        assert_check_fail_any(tag, src, &[sub]);
    }
}

#[test]
fn strict_mvs_uses_clause_read_only_and_undeclared_field() {
    let cases = [
        (
            "uses_ro_mut",
            "module M\nstruct S\n  a: Int64\n  b: Int64\nend\nimpl S\n  def bad(uses(@a))\n    @a = 5\n  end\nend\n",
            "cannot mutate `@a`",
        ),
        (
            "uses_undeclared_read",
            "module M\nstruct S\n  a: Int64\n  b: Int64\nend\nimpl S\n  def bad(uses(@a)) -> Int64\n    @b\n  end\nend\n",
            "cannot access `@b`",
        ),
        (
            "uses_unknown_field",
            "module M\nstruct S\n  a: Int64\nend\nimpl S\n  def bad(uses(@ghost)) -> Int64 = 0\nend\n",
            "unknown field `@ghost`",
        ),
    ];
    for (tag, src, sub) in cases {
        assert_check_fail_any(tag, src, &[sub]);
    }
}

#[test]
fn strict_mvs_views_hidden_in_nested_containers_and_escapes() {
    let cases = [
        (
            "fixed_arr_view",
            "module M\nstruct H\n  xs: FixedArray[StrView, 4]\nend\n",
            "second-class view",
        ),
        (
            "map_view",
            "module M\nstruct H\n  m: Map[String, StrView]\nend\n",
            "second-class view",
        ),
        (
            "opt_arr_view",
            "module M\nstruct H\n  xs: Option[Array[StrView]]\nend\n",
            "second-class view",
        ),
        (
            "arr_lit_view",
            "module M\ndef f(s: StrView)\n  _a = [s]\nend\n",
            "second-class view",
        ),
        (
            "coalesce_escape",
            "module M\ndef leak(o: StrView?) -> StrView\n  loc = \"x=#{1}\"\n  o ?? loc.as_str\nend\n",
            "view escape",
        ),
    ];
    for (tag, src, sub) in cases {
        assert_check_fail_any(tag, src, &[sub]);
    }
}

#[test]
fn strict_no_alloc_subtle_allocation_paths() {
    let cases = [
        (
            "na_interp",
            "module M\nno_alloc\ndef f(x: Int64) -> String = \"val=#{x}\"\n",
        ),
        (
            "na_arr_lit",
            "module M\nno_alloc\ndef f\n  _a = [1, 2, 3]\nend\n",
        ),
        (
            "na_map_lit",
            "module M\nno_alloc\ndef f\n  _m = { \"k\" => 1 }\nend\n",
        ),
        (
            "na_str_upcase",
            "module M\nno_alloc\ndef f(s: StrView) -> String = s.upcase\n",
        ),
        (
            "na_arr_select",
            "module M\nno_alloc\ndef f(xs: Array[Int64]) -> Array[Int64] = xs.select { it > 0 }\n",
        ),
        (
            "na_math_fmt",
            "module M\nno_alloc\ndef f(x: Float64) -> String = Math.fmt_f64(x, 2)\n",
        ),
        (
            "na_env_get",
            "module M\nno_alloc\ndef f -> String = Env.get(\"PATH\")\n",
        ),
        (
            "na_nested_mod",
            "module Outer\nmodule Inner\n  no_alloc\n  def bad\n    _s = String.new\n  end\nend\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["no_alloc"]);
    }
}

#[test]
fn strict_option_narrowing_invalidation_and_for_opt() {
    let cases = [
        (
            "unnarrowed",
            "module M\ndef f(x: Option[Int64]) -> Int64\n  y: Int64 = x\n  y\nend\n",
        ),
        (
            "invalidated_in_if",
            "module M\ndef f(opt: Option[Int64], c: Bool) -> Int64\n  x: Option[Int64] = opt\n  return 0 if x == nil\n  if c\n    x = None\n  end\n  y: Int64 = x\n  y\nend\n",
        ),
        (
            "for_opt_elem",
            "module M\ndef f(xs: Array[Option[Int64]])\n  for x in xs\n    _n: Int64 = x\n  end\nend\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["type mismatch", "cannot apply"]);
    }
}

#[test]
fn strict_undeclared_mut_and_assert_simd_mask_rejected() {
    assert_check_fail_any(
        "undecl_mut",
        "module M\ndef f!(mut x: Int64)\n  x += 1\nend\ndef main\n  f!(mut nonexistent)\nend\n",
        &["undeclared variable `nonexistent`"],
    );
    assert_check_fail_any(
        "assert_simd",
        "module M\ndef f(a: i32x4, b: i32x4)\n  assert(a == b)\nend\n",
        &["SimdVec", "Bool", "type mismatch"],
    );
    assert_check_fail_any(
        "unknown_cpu_feat",
        "module M\ndef f -> Int64\n  dispatch cpu\n  when x86_64(bogus_fake_isa)\n    1\n  else\n    0\n  end\nend\n",
        &["unknown CPU feature"],
    );
}

#[test]
fn strict_mvs_custom_drop_struct_move_and_borrow_rejected() {
    let drop_defs = r##"
struct Guard
  id: Int64
end
impl Drop for Guard
  def drop!
    puts "#{@id}"
  end
end
struct Holder
  g: Guard
end
"##;

    // 1. Passing custom-Drop local into struct constructor moves it; subsequent use fails
    let uam_ctor = format!(
        "module M\n{drop_defs}\ndef main -> Int64\n  g = Guard.new(id: 1)\n  _h = Holder.new(g: g)\n  g.id\nend\n"
    );
    assert_check_fail_any("drop_uam_ctor", &uam_ctor, &["use of moved value"]);

    // 2. Passing custom-Drop local into Some(...) moves it; subsequent use fails
    let uam_some = format!(
        "module M\n{drop_defs}\ndef main -> Int64\n  g = Guard.new(id: 2)\n  _o = Some(g)\n  g.id\nend\n"
    );
    assert_check_fail_any("drop_uam_some", &uam_some, &["use of moved value"]);

    // 3. Moving custom-Drop out of borrowed param into struct constructor fails
    let move_param = format!(
        "module M\n{drop_defs}\ndef steal(g: Guard) -> Holder\n  Holder.new(g: g)\nend\n"
    );
    assert_check_fail_any(
        "drop_move_param",
        &move_param,
        &["cannot move", "Drop", "take", "borrowed"],
    );

    // 4. Moving custom-Drop out of @field into struct constructor fails
    let move_field = format!(
        "module M\n{drop_defs}\nimpl Holder\n  def steal -> Holder\n    Holder.new(g: @g)\n  end\nend\n"
    );
    assert_check_fail_any(
        "drop_move_field",
        &move_field,
        &["cannot move", "Drop", "field", "@g"],
    );

    // 5. Positive: moving owned custom-Drop local into Holder.new without subsequent use passes
    let ok_move = format!(
        "module M\n{drop_defs}\ndef main -> Int64\n  g = Guard.new(id: 9)\n  h = Holder.new(g: take g)\n  h.g.id\nend\n"
    );
    assert_check_ok("drop_move_ok", &ok_move);
}

#[test]
fn strict_arith_add_mismatched_types_rejected() {
    let cases = [
        ("add_i_str", "module M\ndef f\n  _x = 1 + \"2\"\nend\n"),
        ("add_str_i", "module M\ndef f\n  _x = \"a\" + 1\nend\n"),
        ("add_bool_i", "module M\ndef f\n  _x = true + 1\nend\n"),
        ("add_i_bool", "module M\ndef f\n  _x = 1 + false\nend\n"),
        ("add_flt_str", "module M\ndef f\n  _x = 1.5 + \"2\"\nend\n"),
        (
            "add_i_struct",
            "module M\nstruct S\n  v: Int64\nend\ndef f(s: S)\n  _x = 1 + s\nend\n",
        ),
        ("add_bool_bool", "module M\ndef f\n  _x = true + false\nend\n"),
        ("add_i_flt", "module M\ndef f\n  _x = 1 + 1.5\nend\n"),
        ("add_flt_i", "module M\ndef f\n  _x = 1.5 + 1\nend\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["cannot apply", "type mismatch", "incompatible"]);
    }
}

#[test]
fn strict_arith_sub_mismatched_and_non_numeric_rejected() {
    let cases = [
        ("sub_i_bool", "module M\ndef f\n  _x = 1 - false\nend\n"),
        ("sub_str_str", "module M\ndef f\n  _x = \"a\" - \"b\"\nend\n"),
        ("sub_i_str", "module M\ndef f\n  _x = 1 - \"2\"\nend\n"),
        ("sub_bool_bool", "module M\ndef f\n  _x = true - false\nend\n"),
        ("sub_i_flt", "module M\ndef f\n  _x = 1 - 1.5\nend\n"),
        (
            "sub_struct_i",
            "module M\nstruct S\n  v: Int64\nend\ndef f(s: S)\n  _x = s - 1\nend\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["cannot apply", "type mismatch", "incompatible"]);
    }
}

#[test]
fn strict_arith_mul_mismatched_and_str_repeat_rejected() {
    let cases = [
        ("mul_i_str", "module M\ndef f\n  _x = 1 * \"3\"\nend\n"),
        ("mul_str_i", "module M\ndef f\n  _x = \"a\" * 2\nend\n"),
        ("mul_bool_i", "module M\ndef f\n  _x = true * 2\nend\n"),
        ("mul_flt_str", "module M\ndef f\n  _x = 1.5 * \"2\"\nend\n"),
        ("mul_i_flt", "module M\ndef f\n  _x = 2 * 1.5\nend\n"),
        ("mul_bool_bool", "module M\ndef f\n  _x = false * true\nend\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["cannot apply", "type mismatch", "incompatible"]);
    }
}

#[test]
fn strict_arith_div_mod_mismatched_types_rejected() {
    let cases = [
        ("div_i_bool", "module M\ndef f\n  _x = 1 / true\nend\n"),
        ("div_i_str", "module M\ndef f\n  _x = 1 / \"2\"\nend\n"),
        ("div_str_str", "module M\ndef f\n  _x = \"a\" / \"b\"\nend\n"),
        ("mod_i_str", "module M\ndef f\n  _x = 1 % \"2\"\nend\n"),
        ("mod_i_bool", "module M\ndef f\n  _x = 1 % false\nend\n"),
        ("div_flt_i", "module M\ndef f\n  _x = 1.5 / 2\nend\n"),
        ("mod_i_flt", "module M\ndef f\n  _x = 1 % 1.5\nend\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["cannot apply", "type mismatch", "incompatible"]);
    }
}

#[test]
fn strict_arith_valid_exact_types_accepted() {
    let src = r##"
module StrictArithValid

def ok(a: Int64, b: UInt64, x: Float64, y: Float64, s: String, t: StrView, v1: f32x4, v2: f32x4)
  _i = a + 5 - 2 * 3 / 1 % 4
  _u = b + 1_u64
  _f = (x + y) * 2.0 - x / 2.0
  _s1 = s + t
  _s2 = t + s
  _v = (v1 + v2) * 2.0_f32
end
"##;
    assert_check_ok("strict_arith_valid", src);
}

#[test]
fn strict_bitwise_and_or_xor_reject_str_float_bool_struct() {
    let cases = [
        ("band_str_i", "module M\ndef f\n  _x = \"a\" & 1\nend\n"),
        ("bor_i_bool", "module M\ndef f\n  _x = 1 | true\nend\n"),
        ("bxor_flt_flt", "module M\ndef f\n  _x = 1.5 ^ 2.5\nend\n"),
        ("band_flt_i", "module M\ndef f\n  _x = 1.5 & 1\nend\n"),
        ("bor_bool_bool", "module M\ndef f\n  _x = true | false\nend\n"),
        ("band_bool_bool", "module M\ndef f\n  _x = true & false\nend\n"),
        ("bxor_bool_bool", "module M\ndef f\n  _x = true ^ false\nend\n"),
        (
            "band_struct_i",
            "module M\nstruct S\n  v: Int64\nend\ndef f(s: S)\n  _x = s & 1\nend\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["cannot apply", "bitwise", "integer", "type mismatch"]);
    }
}

#[test]
fn strict_shift_shl_shr_reject_non_integer_operands() {
    let cases = [
        ("shl_bool_i", "module M\ndef f\n  _x = true << 1\nend\n"),
        ("shr_i_str", "module M\ndef f\n  _x = 1 >> \"2\"\nend\n"),
        ("shl_flt_i", "module M\ndef f\n  _x = 1.5 << 2\nend\n"),
        ("shl_i_flt", "module M\ndef f\n  _x = 1 << 1.5\nend\n"),
        ("shr_str_i", "module M\ndef f\n  _x = \"a\" >> 1\nend\n"),
        ("shl_i_bool", "module M\ndef f\n  _x = 1 << true\nend\n"),
        (
            "shl_struct_i",
            "module M\nstruct S\n  v: Int64\nend\ndef f(s: S)\n  _x = s << 1\nend\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["cannot apply", "shift", "integer", "type mismatch"]);
    }

    // Positive sanity check: `String << "hi"` remains valid!
    assert_check_ok(
        "string_shl_ok",
        "module M\ndef f -> String\n  mut b = String.new\n  b << \"hi\"\n  b\nend\n",
    );
}

#[test]
fn strict_unary_neg_rejects_str_bool_struct_char() {
    let cases = [
        ("neg_str", "module M\ndef f\n  _x = -\"a\"\nend\n"),
        ("neg_bool", "module M\ndef f\n  _x = -true\nend\n"),
        ("neg_false", "module M\ndef f\n  _x = -false\nend\n"),
        ("neg_char", "module M\ndef f\n  _x = -'a'\nend\n"),
        (
            "neg_struct",
            "module M\nstruct S\n  v: Int64\nend\ndef f(s: S)\n  _x = -s\nend\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["cannot negate", "unary `-`", "numeric", "type mismatch"]);
    }
}

#[test]
fn strict_unary_not_rejects_int_float_str_struct_option() {
    let cases = [
        ("not_int", "module M\ndef f -> Bool = !5\n"),
        ("not_zero", "module M\ndef f -> Bool = !0\n"),
        ("not_flt", "module M\ndef f -> Bool = !1.5\n"),
        ("not_str", "module M\ndef f -> Bool = !\"x\"\n"),
        ("not_opt", "module M\ndef f(o: Option[Int64]) -> Bool = !o\n"),
        (
            "not_struct",
            "module M\nstruct S\n  v: Int64\nend\ndef f(s: S) -> Bool = !s\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["Bool", "unary `!`", "cannot apply", "type mismatch"]);
    }

    // Positive sanity check: `!Bool` and `!SimdVec[Bool]` remain valid
    assert_check_ok(
        "not_valid_ok",
        "module M\ndef f(b: Bool, v: u8x16) -> Bool\n  _m = !(v == 0_u8)\n  !b\nend\n",
    );
}

#[test]
fn strict_logical_and_or_implies_require_bool_operands() {
    let cases = [
        ("and_i_bool", "module M\ndef f -> Bool = 0 && true\n"),
        ("and_bool_i", "module M\ndef f -> Bool = true && 1\n"),
        ("or_str_bool", "module M\ndef f -> Bool = \"a\" || false\n"),
        ("or_bool_i", "module M\ndef f -> Bool = false || 0\n"),
        ("imp_i_i", "module M\ndef f -> Bool = 1 ==> 2\n"),
        ("imp_bool_i", "module M\ndef f -> Bool = true ==> 0\n"),
        ("imp_str_bool", "module M\ndef f -> Bool = \"x\" ==> false\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["Bool", "cannot apply", "logical", "type mismatch"]);
    }
}

#[test]
fn strict_cond_if_elsif_require_bool() {
    let cases = [
        ("if_zero", "module M\ndef f -> Int64\n  if 0 then 1 else 2 end\nend\n"),
        ("if_one", "module M\ndef f -> Int64\n  if 1 then 1 else 2 end\nend\n"),
        ("if_str", "module M\ndef f -> Int64\n  if \"hello\" then 1 else 2 end\nend\n"),
        ("if_flt", "module M\ndef f -> Int64\n  if 1.5 then 1 else 2 end\nend\n"),
        ("if_opt", "module M\ndef f(o: Option[Int64]) -> Int64\n  if o then 1 else 2 end\nend\n"),
        (
            "elsif_int",
            "module M\ndef f(c: Bool) -> Int64\n  if c\n    1\n  elsif 1\n    2\n  else\n    3\n  end\nend\n",
        ),
        (
            "if_struct",
            "module M\nstruct S\n  v: Int64\nend\ndef f(s: S) -> Int64\n  if s then 1 else 2 end\nend\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["Bool", "condition", "type mismatch"]);
    }
}

#[test]
fn strict_cond_while_and_postfix_if_unless_require_bool() {
    let cases = [
        ("while_int", "module M\ndef f\n  while 1\n    break\n  end\nend\n"),
        ("while_str", "module M\ndef f\n  while \"go\"\n    break\n  end\nend\n"),
        ("ret_if_int", "module M\ndef f -> Int64\n  return 1 if 0\n  2\nend\n"),
        ("ret_unless_int", "module M\ndef f -> Int64\n  return 1 unless 0\n  2\nend\n"),
        ("break_if_int", "module M\ndef f\n  while true\n    break if 1\n  end\nend\n"),
        ("next_unless_str", "module M\ndef f\n  while true\n    next unless \"x\"\n    break\n  end\nend\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["Bool", "condition", "guard", "type mismatch"]);
    }
}

#[test]
fn strict_cond_ternary_requires_bool_condition() {
    let cases = [
        ("tern_int", "module M\ndef f -> Int64 = 1 ? 2 : 3\n"),
        ("tern_str", "module M\ndef f -> Int64 = \"a\" ? 1 : 2\n"),
        ("tern_flt", "module M\ndef f -> Bool = 1.5 ? true : false\n"),
        ("tern_opt", "module M\ndef f(o: Option[Int64]) -> Int64 = o ? 1 : 2\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["Bool", "condition", "type mismatch"]);
    }
}

#[test]
fn strict_compound_assign_illegal_operator_on_valid_type() {
    let cases = [
        ("ca_bool_add", "module M\ndef f\n  b: Bool = true\n  b += false\nend\n"),
        ("ca_str_sub", "module M\ndef f\n  s: String = \"a\"\n  s -= \"b\"\nend\n"),
        ("ca_str_mul", "module M\ndef f\n  s: String = \"a\"\n  s *= \"c\"\nend\n"),
        ("ca_str_div", "module M\ndef f\n  s: String = \"a\"\n  s /= \"d\"\nend\n"),
        ("ca_int_add_flt", "module M\ndef f\n  x: Int64 = 1\n  x += 1.5\nend\n"),
        ("ca_flt_add_int", "module M\ndef f\n  x: Float64 = 1.0\n  x += 1\nend\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["compound assignment", "cannot apply", "type mismatch"]);
    }
}

#[test]
fn strict_indexing_array_fixedarray_str_bytes_requires_int() {
    let cases = [
        ("idx_arr_str", "module M\ndef f(a: Array[Int64]) -> Int64 = a[\"0\"]\n"),
        ("idx_arr_bool", "module M\ndef f(a: Array[Int64]) -> Int64 = a[true]\n"),
        ("idx_arr_flt", "module M\ndef f(a: Array[Int64]) -> Int64 = a[1.5]\n"),
        ("idx_fixed_str", "module M\ndef f(a: FixedArray[Int64, 4]) -> Int64 = a[\"0\"]\n"),
        ("idx_str_str", "module M\ndef f(s: StrView) -> UInt8 = s[\"a\"]\n"),
        ("idx_bytes_bool", "module M\ndef f(b: Bytes) -> UInt8 = b[true]\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["index", "integer", "type mismatch"]);
    }
}

#[test]
fn strict_indexing_map_requires_matching_key_type() {
    assert_check_fail_any(
        "map_idx_int",
        "module M\ndef f(m: Map[String, Int64])\n  _v = m[123]\nend\n",
        &["index", "key", "type mismatch"],
    );
    assert_check_fail_any(
        "map_idx_bool",
        "module M\ndef f(m: Map[String, Int64])\n  _v = m[true]\nend\n",
        &["index", "key", "type mismatch"],
    );
    assert_check_ok(
        "map_idx_valid",
        "module M\ndef f(m: Map[String, Int64])\n  _v = m[\"ok\"]\nend\n",
    );
}

#[test]
fn strict_range_bounds_require_matching_int_or_char() {
    let cases = [
        ("rng_str_i", "module M\ndef f\n  for i in \"a\"..10\n    puts i\n  end\nend\n"),
        ("rng_i_str", "module M\ndef f\n  for i in 1..\"z\"\n    puts i\n  end\nend\n"),
        ("rng_bool", "module M\ndef f\n  _r = true..false\nend\n"),
        ("rng_i_flt", "module M\ndef f\n  _r = 1..10.5\nend\n"),
        ("rng_flt_flt", "module M\ndef f\n  _r = 1.0..5.0\nend\n"),
        ("rng_char_i", "module M\ndef f\n  _r = 'a'..10\nend\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["range", "type mismatch", "integer", "Char"]);
    }
}

#[test]
fn strict_coalesce_requires_option_lhs() {
    let cases = [
        ("coal_int", "module M\ndef f -> Int64 = 42 ?? 7\n"),
        ("coal_str", "module M\ndef f -> String = \"hi\" ?? \"bye\"\n"),
        ("coal_bool", "module M\ndef f -> Bool = true ?? false\n"),
        (
            "coal_struct",
            "module M\nstruct S\n  v: Int64\nend\ndef f(a: S, b: S) -> S = a ?? b\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["Option", "??", "type mismatch"]);
    }
}

#[test]
fn strict_match_literal_and_range_pattern_matches_scrutinee() {
    let cases = [
        (
            "pat_int_on_str",
            "module M\ndef f(s: StrView) -> Int64\n  match s\n  when 1 then 0\n  when _ then 1\n  end\nend\n",
        ),
        (
            "pat_str_on_int",
            "module M\ndef f(n: Int64) -> Int64\n  match n\n  when \"hi\" then 0\n  when _ then 1\n  end\nend\n",
        ),
        (
            "pat_int_on_bool",
            "module M\ndef f(b: Bool) -> Int64\n  match b\n  when 1 then 0\n  when _ then 1\n  end\nend\n",
        ),
        (
            "pat_nil_on_int",
            "module M\ndef f(n: Int64) -> Int64\n  match n\n  when nil then 0\n  when _ then 1\n  end\nend\n",
        ),
        (
            "pat_range_on_str",
            "module M\ndef f(s: StrView) -> Int64\n  match s\n  when 0..9 then 0\n  when _ then 1\n  end\nend\n",
        ),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["pattern", "match", "type mismatch", "Option"]);
    }
}

#[test]
fn strict_simd_arithmetic_and_bitwise_mismatched_lanes_and_types() {
    let cases = [
        ("simd_add_kind", "module M\ndef f(a: i32x4, b: f32x4)\n  _v = a + b\nend\n"),
        ("simd_add_lanes", "module M\ndef f(a: i32x4, b: i32x8)\n  _v = a + b\nend\n"),
        ("simd_band_flt", "module M\ndef f(a: f32x4, b: f32x4)\n  _v = a & b\nend\n"),
        ("simd_shl_flt", "module M\ndef f(a: f32x4)\n  _v = a << 1\nend\n"),
        ("simd_add_str", "module M\ndef f(a: i32x4)\n  _v = a + \"x\"\nend\n"),
        ("simd_add_flt_sc", "module M\ndef f(a: i32x4)\n  _v = a + 1.5\nend\n"),
    ];
    for (tag, src) in cases {
        assert_check_fail_any(tag, src, &["cannot apply", "SimdVec", "type mismatch", "integer"]);
    }
}

// ============================================================================
// PART B: Deep `demantoid-verify` Solver & Contract Stress Tests (34 tests)
// ============================================================================

#[test]
fn solver_pos_multi_var_lia_budget_conservation() {
    let src = r##"
module SolverLia5Var

verified total def split_budget(total: Int64, a: Int64, b: Int64, c: Int64) -> rem: Int64
  requires total >= 0 && total <= 1_000_000
  requires a >= 0 && b >= 0 && c >= 0
  requires a + b + c <= total
  ensures  rem >= 0 && rem <= total
  ensures  a + b + c + rem == total
  s1 = total - a
  s2 = s1 - b
  s2 - c
end

def main -> Int64
  puts "#{split_budget(1000, 250, 300, 150)}"
  0
end
"##;
    assert_verify_and_run_pass("solver_lia_5var", src, 2, "300");
}

#[test]
fn solver_neg_multi_var_lia_budget_off_by_one() {
    let src = r##"
module SolverLia5VarBad

verified total def split_budget_bad(total: Int64, a: Int64, b: Int64, c: Int64) -> rem: Int64
  requires total >= 0 && total <= 1_000_000
  requires a >= 0 && b >= 0 && c >= 0
  requires a + b + c <= total
  ensures  rem >= 1
  total - a - b - c
end
"##;
    assert_verify_fail("solver_lia_5var_bad", src, Some("postcondition"));
}

#[test]
fn solver_pos_gmi_modular_lcm_and_divisibility_chain() {
    let src = r##"
module SolverGmiChain

verified total def div12_implies_div3_and_div4(x: Int64) -> res: Bool
  requires x >= 0 && (x % 12) == 0
  ensures  res == true
  (x % 3) == 0 && (x % 4) == 0
end

verified total def sum_div6_implies_div3(a: Int64, b: Int64) -> res: Int64
  requires a >= 0 && a <= 1_000_000 && (a % 6) == 0
  requires b >= 0 && b <= 1_000_000 && (b % 6) == 0
  ensures  res == 0
  (a + b) % 3
end

verified total def shift_multiple_of_8(a: Int64) -> res: Int64
  requires a >= 0 && a <= 1_000_000 && (a % 8) == 0
  ensures  res == 0
  (a + 16) % 8
end

def main -> Int64
  puts "#{div12_implies_div3_and_div4(36)},#{sum_div6_implies_div3(18, 24)},#{shift_multiple_of_8(40)}"
  0
end
"##;
    assert_verify_and_run_pass("solver_gmi_chain", src, 6, "true,0,0");
}

#[test]
fn solver_neg_gmi_false_divisibility_converse() {
    let src1 = r##"
module SolverGmiBad1
verified total def div4_not_div8(x: Int64) -> res: Int64
  requires x >= 0 && (x % 4) == 0
  ensures  res == 0
  x % 8
end
"##;
    assert_verify_fail("solver_gmi_bad1", src1, Some("postcondition"));

    let src2 = r##"
module SolverGmiBad2
verified total def sum_div3_not_div6(a: Int64, b: Int64) -> res: Int64
  requires a >= 0 && a <= 1000 && (a % 3) == 0
  requires b >= 0 && b <= 1000 && (b % 3) == 0
  ensures  res == 0
  (a + b) % 6
end
"##;
    assert_verify_fail("solver_gmi_bad2", src2, Some("postcondition"));
}

#[test]
fn solver_pos_nonlinear_bilinear_and_scaled_ratio_bounds() {
    let src = r##"
module SolverNonlinearBilinear

verified total def lerp_int(a: Int64, b: Int64, w: Int64) -> res: Int64
  requires 0 <= a && a <= b && b <= 1_000_000
  requires 0 <= w && w <= 100
  ensures  a <= res && res <= b
  a + ((b - a) * w) / 100
end

verified total def fee_net_split(amount: UInt64, bps: UInt64) -> net: UInt64
  requires bps <= 10_000_u64
  ensures  net <= amount
  fee = ((amount.to_u128 * bps.to_u128) / 10_000_u128).to_u64_exact
  amount - fee
end

def main -> Int64
  puts "#{lerp_int(100, 200, 25)},#{fee_net_split(10_000_u64, 500_u64)}"
  0
end
"##;
    assert_verify_and_run_pass("solver_nl_bilinear", src, 5, "125,9500");
}

#[test]
fn solver_neg_nonlinear_bilinear_mutated_weight_overflow() {
    let src = r##"
module SolverNonlinearBad

verified total def lerp_bad_w(a: Int64, b: Int64, w: Int64) -> res: Int64
  requires 0 <= a && a <= b && b <= 1_000_000
  requires 0 <= w && w <= 101
  ensures  a <= res && res <= b
  a + ((b - a) * w) / 100
end
"##;
    assert_verify_fail("solver_nl_bad", src, Some("postcondition"));
}

#[test]
fn solver_pos_64bit_boundary_arithmetic_near_max_and_min() {
    let src = r##"
module Solver64BitBounds

verified total def safe_u64_midpoint(lo: UInt64, hi: UInt64) -> mid: UInt64
  requires lo <= hi
  ensures  lo <= mid && mid <= hi
  lo + (hi - lo) / 2_u64
end

verified total def safe_i64_dist(a: Int64, b: Int64) -> d: Int64
  requires a >= 0 && b >= 0
  ensures  d >= 0
  if a >= b then a - b else b - a end
end

def main -> Int64
  m = safe_u64_midpoint(UInt64::MAX - 10_u64, UInt64::MAX)
  d = safe_i64_dist(Int64::MAX, Int64::MAX - 42)
  puts "#{UInt64::MAX - m},#{d}"
  0
end
"##;
    assert_verify_and_run_pass("solver_64_bounds", src, 4, "5,42");
}

#[test]
fn solver_neg_64bit_midpoint_naive_overflow() {
    let src = r##"
module Solver64BitOverflow

verified total def naive_u64_midpoint(lo: UInt64, hi: UInt64) -> mid: UInt64
  requires lo <= hi
  ensures  lo <= mid && mid <= hi
  (lo + hi) / 2_u64
end
"##;
    assert_verify_fail("solver_64_overflow", src, Some("Demantoid native verifier"));
}

#[test]
fn solver_pos_128bit_boundary_arithmetic_and_div_safe() {
    let src = r##"
module Solver128BitBounds

verified total def safe_i128_div(a: Int128, b: Int128) -> res: Int128
  requires b != 0 && !(a == Int128::MIN && b == -1)
  ensures  res == a / b
  a / b
end

verified total def wide_u128_ratio(a: UInt64, b: UInt64, d: UInt64) -> res: UInt128
  requires d > 0_u64
  ensures  res <= a.to_u128 * b.to_u128
  (a.to_u128 * b.to_u128) / d.to_u128
end

def main -> Int64
  puts "#{safe_i128_div(-100_i128, 7_i128)},#{wide_u128_ratio(1_000_000_u64, 1_000_000_u64, 10_000_u64)}"
  0
end
"##;
    assert_verify_and_run_pass("solver_128_bounds", src, 4, "-14,100000000");
}

#[test]
fn solver_neg_128bit_boundary_missing_guard_and_overflow() {
    let src_neg = r##"
module Solver128NegMin
verified total def bad_neg128(x: Int128) -> res: Int128
  requires x < 0
  ensures  res > 0
  -x
end
"##;
    assert_verify_fail("solver_128_negmin", src_neg, Some("Demantoid native verifier"));

    let src_add = r##"
module Solver128AddOv
verified total def bad_add128(x: Int128) -> res: Int128
  requires x >= 0
  ensures  res > x
  x + 1_i128
end
"##;
    assert_verify_fail("solver_128_addov", src_add, Some("Demantoid native verifier"));
}

#[test]
fn solver_pos_state_machine_5_mut_methods_with_invariants() {
    let src = r##"
module SolverStateMachine5

struct TokenBucket
  tokens: Int64
  cap: Int64
  spent: Int64

  invariant 0 <= @cap && @cap <= 10_000
  invariant 0 <= @tokens && @tokens <= @cap
  invariant 0 <= @spent && @spent <= 1_000_000
end

impl TokenBucket
  verified total def refill!(amt: Int64)
    requires amt >= 0 && amt <= 10_000
    ensures  @tokens >= old(@tokens) && @tokens <= @cap
    nxt = @tokens + amt
    @tokens = if nxt > @cap then @cap else nxt end
  end

  verified total def consume!(cost: Int64) -> ok: Bool
    requires cost >= 0 && cost <= 10_000
    requires @spent <= 990_000
    ensures  ok  ==> (@tokens == old(@tokens) - cost && @spent == old(@spent) + cost)
    ensures  !ok ==> (@tokens == old(@tokens) && @spent == old(@spent))
    return false if @tokens < cost
    @tokens -= cost
    @spent += cost
    true
  end

  verified total def reserve_two! -> ok: Bool
    requires @spent <= 990_000
    ensures  ok  ==> @tokens == old(@tokens) - 2
    ensures  !ok ==> @tokens == old(@tokens)
    return false if @tokens < 2
    @tokens -= 2
    @spent += 2
    true
  end

  verified total def drain! -> drained: Int64
    ensures @tokens == 0
    ensures drained == old(@tokens)
    d = @tokens
    @tokens = 0
    d
  end

  verified total def available -> res: Int64
    ensures res >= 0 && res <= @cap
    @tokens
  end
end

def main -> Int64
  b = TokenBucket.new(tokens: 5, cap: 10, spent: 0)
  b.refill!(20)
  c1 = b.consume!(4)
  c2 = b.reserve_two!
  av = b.available
  dr = b.drain!
  puts "#{c1},#{c2},#{av},#{dr},#{b.tokens},#{b.spent}"
  0
end
"##;
    assert_verify_and_run_pass("solver_sm5", src, 14, "true,true,4,4,0,6");
}

#[test]
fn solver_neg_state_machine_one_method_breaks_invariant() {
    let src = r##"
module SolverStateMachineBad

struct TokenBucket
  tokens: Int64
  cap: Int64

  invariant 0 <= @cap && @cap <= 10_000
  invariant 0 <= @tokens && @tokens <= @cap
end

impl TokenBucket
  verified total def bad_refill!(amt: Int64)
    requires amt >= 0 && amt <= 10_000
    @tokens += amt
  end
end
"##;
    assert_verify_fail("solver_sm_bad", src, Some("struct invariant"));
}

#[test]
fn solver_pos_nested_state_machine_two_level_invariants() {
    let src = r##"
module SolverNestedSM

struct BoundedQueue
  len: Int64
  cap: Int64

  invariant 0 <= @cap && @cap <= 100
  invariant 0 <= @len && @len <= @cap
end

impl BoundedQueue
  verified total def push_one! -> ok: Bool
    ensures ok  ==> @len == old(@len) + 1
    ensures !ok ==> @len == old(@len)
    return false if @len == @cap
    @len += 1
    true
  end

  verified total def pop_one! -> ok: Bool
    ensures ok  ==> @len == old(@len) - 1
    ensures !ok ==> @len == old(@len)
    return false if @len == 0
    @len -= 1
    true
  end
end

struct DualQueue
  high: BoundedQueue
  low: BoundedQueue
end

impl DualQueue
  verified total def enqueue_high! -> ok: Bool
    @high.push_one!()
  end

  verified total def enqueue_low! -> ok: Bool
    @low.push_one!()
  end

  verified total def dequeue_any! -> ok: Bool
    return true if @high.pop_one!()
    @low.pop_one!()
  end
end

def main -> Int64
  dq = DualQueue.new(
    high: BoundedQueue.new(len: 0, cap: 2),
    low: BoundedQueue.new(len: 0, cap: 2)
  )
  _ = dq.enqueue_high!
  _ = dq.enqueue_low!
  _ = dq.dequeue_any!
  puts "#{dq.high.len},#{dq.low.len}"
  0
end
"##;
    assert_verify_and_run_pass("solver_nested_sm", src, 8, "0,1");
}

#[test]
fn solver_neg_nested_state_machine_corrupts_inner_then_calls_verified() {
    let src = r##"
module SolverNestedSMBad

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

impl[const N: Size] Inner[N]
  verified total def reset!
    @len = 0
  end
end

struct Outer
  buf: Inner[4]
end

impl Outer
  verified total def sneaky!
    @buf.len = 999
    @buf.reset!()
  end
end
"##;
    assert_verify_fail("solver_nested_sm_bad", src, Some("struct invariant"));
}

#[test]
fn solver_pos_mccarthy_row_three_distinct_indices_and_fields() {
    let src = r##"
module SolverMcCarthy3

struct Record
  a: Int64
  b: Int64
end

struct Store
  recs: Array[Record]
end

impl Store
  verified total def update_pair_preserve_third!(
    i: Size,
    j: Size,
    k: Size,
    va: Int64,
    vb: Int64
  )
    requires i < @recs.size && j < @recs.size && k < @recs.size
    requires i != j && i != k && j != k
    ensures  @recs[i].a == va
    ensures  @recs[i].b == old(@recs[i].b)
    ensures  @recs[j].b == vb
    ensures  @recs[j].a == old(@recs[j].a)
    ensures  @recs[k].a == old(@recs[k].a) && @recs[k].b == old(@recs[k].b)

    @recs[i].a = va
    @recs[j].b = vb
  end
end

def main -> Int64
  st = Store.new(recs: [
    Record.new(a: 1, b: 2),
    Record.new(a: 3, b: 4),
    Record.new(a: 5, b: 6)
  ])
  st.update_pair_preserve_third!(0, 1, 2, 10, 40)
  puts "#{st.recs[0].a},#{st.recs[0].b},#{st.recs[1].a},#{st.recs[1].b},#{st.recs[2].a},#{st.recs[2].b}"
  0
end
"##;
    assert_verify_and_run_pass("solver_row_3", src, 5, "10,2,3,40,5,6");
}

#[test]
fn solver_neg_mccarthy_row_missing_one_distinctness_pair() {
    let src = r##"
module SolverMcCarthy3Bad

struct Record
  a: Int64
  b: Int64
end

struct Store
  recs: Array[Record]
end

impl Store
  verified total def bad_update!(i: Size, j: Size, k: Size, va: Int64, vb: Int64)
    requires i < @recs.size && j < @recs.size && k < @recs.size
    requires i != j && i != k
    ensures  @recs[k].b == old(@recs[k].b)

    @recs[i].a = va
    @recs[j].b = vb
  end
end
"##;
    assert_verify_fail("solver_row_3_bad", src, Some("postcondition"));
}

#[test]
fn solver_pos_nested_forall_prefix_and_slice_invariants() {
    let src = r##"
module SolverForallRanges

struct Flags[const N: Size]
  a: FixedArray[Bool, N]
end

impl[const N: Size] Flags[N]
  verified total def inclusive_implies_exclusive_and_edge(n: Size) -> Bool
    requires n < N
    requires forall k in 0..=n: @a[k]
    ensures  forall k in 0...n: @a[k]
    ensures  @a[n]
    true
  end
end
"##;
    assert_verify_pass("solver_forall_ranges", src, 2);
}

#[test]
fn solver_neg_forall_binder_capture_and_diagonal_soundness() {
    let src_capture = r##"
module SolverForallCapture
verified total def bad_capture(k: Size) -> Size
  x = k
  i: Size = 0
  while i < 1
    invariant i <= 1
    invariant forall k in 0...10: x == k
    decreases 1 - i
    i += 1
  end
  i
end
"##;
    assert_verify_fail("solver_forall_capture", src_capture, Some("Demantoid native verifier"));

    let src_diag = r##"
module SolverForallDiag
struct Grid[const N: Size]
  cells: FixedArray[FixedArray[Bool, N], N]
end
impl[const N: Size] Grid[N]
  verified total def bad_diag(k: Size) -> Bool
    requires N > 1 && k < N && @cells[k].size == N
    requires forall k in 0...N: @cells[k][k]
    ensures  @cells[k].view.count(|u| !u) == 0
    true
  end
end
"##;
    assert_verify_fail("solver_forall_diag", src_diag, Some("postcondition"));
}

#[test]
fn solver_pos_div_safe_mixed_signed_unsigned_widths() {
    let src = r##"
module SolverDivSafeMixed

verified total def mod_u8(a: UInt8, b: UInt8) -> res: UInt8
  requires b > 0_u8
  ensures  res < b
  a % b
end

verified total def mod_u16(a: UInt16, b: UInt16) -> res: UInt16
  requires b > 0_u16
  ensures  res < b
  a % b
end

verified total def div_u32(a: UInt32, b: UInt32) -> res: UInt32
  requires b > 0_u32
  ensures  res <= a
  a / b
end

verified total def safe_i16_div(a: Int16, b: Int16) -> res: Int16
  requires b != 0 && !(a == Int16::MIN && b == -1)
  ensures  res == a / b
  a / b
end

def main -> Int64
  puts "#{mod_u8(200_u8, 7_u8)},#{mod_u16(1000_u16, 13_u16)},#{div_u32(99_u32, 4_u32)},#{safe_i16_div(-50_i16, 6_i16)}"
  0
end
"##;
    assert_verify_and_run_pass("solver_div_mixed", src, 8, "4,12,24,-8");
}

#[test]
fn solver_neg_div_safe_narrow_int8_and_int16_min_neg1() {
    let src_i8 = r##"
module SolverNegI8Div
verified total def bad8(a: Int8, b: Int8) -> res: Int8
  requires b != 0
  a / b
end
"##;
    assert_verify_fail("solver_neg_i8_div", src_i8, Some("-128"));

    let src_i16 = r##"
module SolverNegI16Div
verified total def bad16(a: Int16, b: Int16) -> res: Int16
  requires b != 0
  a / b
end
"##;
    assert_verify_fail("solver_neg_i16_div", src_i16, Some("-32768"));
}

#[test]
fn solver_pos_spec_def_and_proof_chained_two_transfers() {
    let src = r##"
module SolverSpecProofChain

type PosU64 = UInt64 where self > 0

struct Account
  balance: UInt64
end

enum TxErr = Insufficient | Overflow

struct Book
  accounts: Array[Account]
end

impl Book
  spec def supply -> Int
    @accounts.view.map(|a| a.balance.to_int).sum
  end

  verified total def move_funds!(i: Size, j: Size, amt: PosU64) -> res: Result[Unit, TxErr]
    requires i < @accounts.size && j < @accounts.size && i != j
    ensures  supply == old(supply)

    fa = @accounts[i]
    ta = @accounts[j]
    return Err(TxErr::Insufficient) if fa.balance < amt
    nb = ta.balance.checked_add(amt) or return Err(TxErr::Overflow)
    @accounts[i].balance = fa.balance - amt
    @accounts[j].balance = nb

    proof {
      Seq.lemma_sum_two_updates(@accounts.view, i, -amt.to_int, j, amt.to_int)
    }

    Ok(Unit)
  end
end

def main -> Int64
  b = Book.new(accounts: [
    Account.new(balance: 200_u64),
    Account.new(balance: 100_u64),
    Account.new(balance: 50_u64)
  ])
  _ = b.move_funds!(0, 1, 40_u64)
  _ = b.move_funds!(1, 2, 25_u64)
  puts "#{b.accounts[0].balance},#{b.accounts[1].balance},#{b.accounts[2].balance}"
  0
end
"##;
    assert_verify_and_run_pass("solver_spec_chain", src, 2, "160,115,75");
}

#[test]
fn solver_neg_spec_def_false_ensures_and_wrong_proof_delta() {
    let src_spec = r##"
module SolverBadSpec
spec def contra(x: Int64) -> r: Int64
  ensures r == 0 && r == 1
  contra(x)
end
verified total def exploit(x: Int64) -> r: Int64
  ensures r == 42
  c = contra(x)
  if c == 0 then 0 else 42 end
end
"##;
    assert_verify_fail("solver_bad_spec", src_spec, Some("decreases"));

    let src_delta = r##"
module SolverBadProofDelta
type PosU64 = UInt64 where self > 0
struct Acc
  balance: UInt64
end
struct Book
  accounts: Array[Acc]
end
impl Book
  spec def supply -> Int
    @accounts.view.map(|a| a.balance.to_int).sum
  end
  verified total def bad_move!(i: Size, j: Size, amt: PosU64)
    requires i < @accounts.size && j < @accounts.size && i != j
    requires @accounts[i].balance >= amt
    requires @accounts[j].balance <= UInt64::MAX - amt
    ensures  supply == old(supply)
    @accounts[i].balance = @accounts[i].balance - amt
    @accounts[j].balance = @accounts[j].balance + amt
    proof {
      Seq.lemma_sum_two_updates(@accounts.view, i, amt.to_int, j, amt.to_int)
    }
  end
end
"##;
    assert_verify_fail("solver_bad_proof_delta", src_delta, Some("proof lemma"));
}

#[test]
fn solver_pos_bitwise_mask_shift_align_composition() {
    let src = r##"
module SolverBitwiseCompose

verified total def aligned_plus_page_still_aligned(addr: UInt64) -> res: Bool
  requires addr <= UInt64::MAX - 4096_u64
  requires (addr & 4095_u64) == 0_u64
  ensures  res == true
  ((addr + 4096_u64) & 4095_u64) == 0_u64
end

verified total def split_reconstruct_nibble(x: UInt64) -> res: UInt64
  ensures res == x
  ((x >> 4) * 16_u64) + (x & 15_u64)
end

verified total def shl_shr_roundtrip(x: UInt64) -> res: UInt64
  requires x <= 1_000_000_u64
  ensures  res == x
  (x << 3) >> 3
end

def main -> Int64
  puts "#{aligned_plus_page_still_aligned(8192_u64)},#{split_reconstruct_nibble(123_u64)},#{shl_shr_roundtrip(456_u64)}"
  0
end
"##;
    assert_verify_and_run_pass("solver_bit_compose", src, 6, "true,123,456");
}

#[test]
fn solver_neg_bitwise_shift_overflow_and_wrong_composition() {
    let src_rt = r##"
module SolverBitRoundtripBad
verified total def bad_roundtrip(x: UInt64) -> res: UInt64
  ensures res == x
  (x << 3) >> 3
end
"##;
    assert_verify_fail("solver_bit_rt_bad", src_rt, Some("Demantoid native verifier"));

    let src_shr64 = r##"
module SolverBitShr64Bad
verified total def bad_shr64(x: UInt64) -> res: UInt64
  x >> 64
end
"##;
    assert_verify_fail("solver_bit_shr64_bad", src_shr64, Some("Demantoid native verifier"));
}

#[test]
fn solver_pos_while_loop_coupled_dual_counters_invariant() {
    let src = r##"
module SolverCoupledLoop

verified total def meet_in_middle(n: Int64) -> res: Int64
  requires n >= 0 && n <= 10_000 && (n % 2) == 0
  ensures  res == n / 2
  lo: Int64 = 0
  hi: Int64 = n
  while lo < hi
    invariant 0 <= lo && lo <= hi && hi <= n
    invariant lo + hi == n
    decreases hi - lo
    lo += 1
    hi -= 1
  end
  lo
end

def main -> Int64
  puts "#{meet_in_middle(20)},#{meet_in_middle(0)}"
  0
end
"##;
    assert_verify_and_run_pass("solver_coupled_loop", src, 6, "10,0");
}

#[test]
fn solver_neg_while_loop_coupled_counters_broken_step() {
    let src = r##"
module SolverCoupledLoopBad

verified total def bad_meet(n: Int64) -> res: Int64
  requires n >= 0 && n <= 10_000 && (n % 2) == 0
  ensures  res == n / 2
  lo: Int64 = 0
  hi: Int64 = n
  while lo < hi
    invariant 0 <= lo && lo <= hi && hi <= n
    invariant lo + hi == n
    decreases hi - lo
    lo += 1
    hi -= 2
  end
  lo
end
"##;
    assert_verify_fail("solver_coupled_bad", src, Some("loop invariant preservation"));
}

#[test]
fn solver_pos_recursion_with_accumulator_and_decreases() {
    let src = r##"
module SolverRecAcc

verified total def down_add(n: Int64, acc: Int64) -> res: Int64
  requires n >= 0 && n <= 1_000
  requires acc >= 0 && acc + n <= 100_000
  decreases n
  ensures  res == acc + n
  if n == 0
    acc
  else
    down_add(n - 1, acc + 1)
  end
end

def main -> Int64
  puts "#{down_add(15, 100)}"
  0
end
"##;
    assert_verify_and_run_pass("solver_rec_acc", src, 3, "115");
}

#[test]
fn solver_neg_recursion_mutual_cycle_rejected() {
    let src = r##"
module SolverMutualCycle

verified total def ping(n: Int64) -> res: Int64
  ensures true
  pong(n)
end

verified total def pong(n: Int64) -> res: Int64
  ensures true
  ping(n)
end
"##;
    assert_verify_fail("solver_mutual_cycle", src, Some("mutually recursive"));
}

#[test]
fn solver_neg_mutual_recursion_via_unverified_helper_even_with_ensures_true() {
    let src = r##"
module SolverMutualUnverified

def unverified_bounce(n: Int64) -> Int64
  verified_loop(n)
end

verified total def verified_loop(n: Int64) -> res: Int64
  ensures true
  unverified_bounce(n)
end
"##;
    assert_verify_fail("solver_mutual_unverified", src, Some("mutually recursive"));
}

#[test]
fn solver_pos_adt_option_result_pipeline_with_or_return() {
    let src = r##"
module SolverAdtPipeline

enum PipeErr = Overflow | Zero

verified total def safe_add_and_scale(a: UInt64, b: UInt64) -> res: Result[UInt64, PipeErr]
  ensures match res
    when Ok(v) then v >= a && v >= b && v == a + b
    when Err(_) then true
  end
  sum = a.checked_add(b) or return Err(PipeErr::Overflow)
  Ok(sum)
end

def main -> Int64
  r1 = match safe_add_and_scale(40_u64, 2_u64)
    when Ok(v) then v.to_i64
    when Err(_) then -1
  end
  r2 = match safe_add_and_scale(UInt64::MAX, 1_u64)
    when Ok(v) then v.to_i64
    when Err(_) then -1
  end
  puts "#{r1},#{r2}"
  0
end
"##;
    assert_verify_and_run_pass("solver_adt_pipe", src, 1, "42,-1");
}

#[test]
fn solver_neg_adt_or_return_and_if_cond_havoc_soundness() {
    let src_cond = r##"
module SolverCondHavoc
def zero_x!(mut x: Int64) -> Bool
  x = 0
  true
end
verified total def bad_cond(mut x: Int64) -> Int64
  if x > 0 && zero_x!(mut x)
    10 / x
  else
    0
  end
end
"##;
    assert_verify_fail("solver_cond_havoc", src_cond, Some("division safety"));

    let src_lhs = r##"
module SolverLhsRet
verified total def bad_lhs(mut arr: FixedArray[Int64, 4], opt: Int64?) -> r: Int64
  ensures r == 1
  arr[opt or return 0] = 1
  1
end
"##;
    assert_verify_fail("solver_lhs_ret", src_lhs, Some("postcondition"));

    let src_leak = r##"
module SolverGuardLeak
verified total def bad_leak(flag: Bool, a: UInt64, b: UInt64) -> Int64
  _c = flag || ((a.checked_add(b) or return 0) > 0)
  if flag
    1 / 0
  else
    0
  end
end
"##;
    assert_verify_fail("solver_guard_leak", src_leak, Some("division safety"));
}

#[test]
fn solver_pos_const_generic_distinct_instantiations_and_bounds() {
    let src = r##"
module SolverConstGenOk

struct SlotBuf[const N: Size]
  len: Size
  invariant N > 0
  invariant @len <= N
end

impl[const N: Size] SlotBuf[N]
  verified total def cap -> r: Size
    ensures r == N
    N
  end
end

verified total def caps_ordered(a: SlotBuf[4], b: SlotBuf[8]) -> res: Size
  ensures res <= 12
  a.len + b.len
end
"##;
    assert_verify_pass("solver_const_gen_ok", src, 2);
}

#[test]
fn solver_neg_const_generic_distinct_instantiations_not_equal() {
    let src_eq = r##"
module SolverConstGenBadEq
struct Ring[const N: Size]
  len: Size
end
impl[const N: Size] Ring[N]
  verified total def cap -> r: Size
    ensures r == N
    N
  end
end
verified total def bad_caps(a: Ring[4], b: Ring[8]) -> r: Bool
  ensures r == true
  a.cap == b.cap
end
"##;
    assert_verify_fail("solver_const_gen_badeq", src_eq, Some("postcondition"));

    let src_cap = r##"
module SolverConstGenBadCap
struct Buf[const N: Size]
  used: FixedArray[Bool, N]
end
verified total def cross_buf(a: Buf[4], N: Size) -> Bool
  requires N == 0
  ensures  a.used.view.count(|u| !u) == 0
  true
end
"##;
    assert_verify_fail("solver_const_gen_badcap", src_cap, Some("postcondition"));
}

#[test]
fn solver_pos_pattern_match_exhaustiveness_and_guard_propagation() {
    let src = r##"
module SolverPatternProp

const ERR_ZERO: Int64 = 0
const ERR_NEG: Int64 = -1

verified total def safe_classify_div(a: Int64, b: Int64) -> res: Int64
  ensures (b == 0 || b == -1 ==> res == 0)
  ensures (b in 1..=10 ==> res == 100 / b)
  match b
  when ERR_ZERO, ERR_NEG
    0
  when 1..=10
    100 / b
  when _
    a / b
  end
end

def main -> Int64
  puts "#{safe_classify_div(50, 0)},#{safe_classify_div(50, -1)},#{safe_classify_div(50, 5)},#{safe_classify_div(50, 25)}"
  0
end
"##;
    assert_verify_and_run_pass("solver_pat_prop", src, 4, "0,0,20,2");
}

#[test]
fn solver_neg_pattern_shadow_and_non_covering_range_div() {
    let src_shadow = r##"
module SolverPatShadow
verified total def bad_shadow -> Int64
  x = 0
  match Some(5)
  when Some(x)
    x
  when None
    0
  end
  10 / x
end
"##;
    assert_verify_fail("solver_pat_shadow", src_shadow, Some("division safety"));

    let src_range = r##"
module SolverPatRange
verified total def bad_range_div(a: Int64, b: Int64) -> Int64
  requires !(a == Int64::MIN && b == -1)
  match b
  when 1..10
    a / b
  when _
    a / b
  end
end
"##;
    assert_verify_fail("solver_pat_range", src_range, Some("division safety"));
}
