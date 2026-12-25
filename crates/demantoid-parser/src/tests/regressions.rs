use demantoid_ast::*;

use super::{first_fn, first_fn_stmts};
use crate::parse_str;

#[test]
fn for_in_loops_and_impl_for_coexist_and_yield_forms() {
    let prog = parse_str(
        r#"
impl Enumerable[Int64] for MySeq
  def each
for i in 0..10
  yield i
end
for (k, v) in headers
  yield(k, v)
end
for x in arr
  yield if x > 0
  r = yield(x) + 1
end
  end
end
"#,
    )
    .expect("should parse impl-for, for-in, and yield");
    let im = match &prog.items[0].kind {
        ItemKind::Impl(im) => im,
        other => panic!("expected Impl, got {other:?}"),
    };
    assert!(im.trait_ty.is_some());
    let stmts = match im.methods[0].body.as_ref().unwrap() {
        FnBody::Block(s) => s,
        _ => panic!("expected block"),
    };
    assert_eq!(stmts.len(), 3);
    // 1. for i in 0..10 { yield i }
    match &stmts[0].kind {
        StmtKind::For {
            pattern,
            iter,
            body,
        } => {
            assert!(matches!(pattern, Pattern::Ident(s) if s == "i"));
            assert!(matches!(iter.kind, ExprKind::Range { .. }));
            assert!(matches!(
                &body[0].kind,
                StmtKind::Expr(Expr {
                    kind: ExprKind::Yield(a),
                    ..
                }) if a.len() == 1
            ));
        }
        other => panic!("expected For, got {other:?}"),
    }
    // 2. for (k, v) in headers { yield(k, v) }
    match &stmts[1].kind {
        StmtKind::For { pattern, body, .. } => {
            assert!(matches!(pattern, Pattern::Tuple(ps) if ps.len() == 2));
            assert!(matches!(
                &body[0].kind,
                StmtKind::Expr(Expr {
                    kind: ExprKind::Yield(a),
                    ..
                }) if a.len() == 2
            ));
        }
        other => panic!("expected For tuple, got {other:?}"),
    }
    // 3. yield if x > 0 and r = yield(x) + 1
    match &stmts[2].kind {
        StmtKind::For { body, .. } => {
            assert!(matches!(
                &body[0].kind,
                StmtKind::Expr(Expr {
                    kind: ExprKind::If { then_branch, .. },
                    ..
                }) if matches!(
                    &then_branch[0].kind,
                    StmtKind::Expr(Expr { kind: ExprKind::Yield(a), .. }) if a.is_empty()
                )
            ));
            assert!(matches!(
                &body[1].kind,
                StmtKind::Assign {
                    value: Expr {
                        kind: ExprKind::Binary {
                            op: BinOp::Add,
                            left,
                            ..
                        },
                        ..
                    },
                    ..
                } if matches!(&left.kind, ExprKind::Yield(a) if a.len() == 1)
            ));
        }
        other => panic!("expected For, got {other:?}"),
    }
}

#[test]
fn default_parameter_values_and_inline_where_coexist() {
    let f = first_fn(
        r#"
def connect(
  host: StrView,
  port: Int64 where 0 < port <= 65535 = 8080,
  timeout: Int64 = 5000 where timeout >= 0
) -> Int64
  port + timeout
end
"#,
    );
    assert_eq!(f.params.len(), 3);
    assert_eq!(f.contracts.len(), 2);
    match &f.params[0] {
        Param::Regular { name, default, .. } => {
            assert_eq!(name, "host");
            assert!(default.is_none());
        }
        other => panic!("expected Regular, got {other:?}"),
    }
    match &f.params[1] {
        Param::Regular { name, default, .. } => {
            assert_eq!(name, "port");
            assert!(matches!(
                default,
                Some(Expr { kind: ExprKind::IntLit(s), .. }) if s == "8080"
            ));
        }
        other => panic!("expected Regular, got {other:?}"),
    }
    match &f.params[2] {
        Param::Regular { name, default, .. } => {
            assert_eq!(name, "timeout");
            assert!(matches!(
                default,
                Some(Expr { kind: ExprKind::IntLit(s), .. }) if s == "5000"
            ));
        }
        other => panic!("expected Regular, got {other:?}"),
    }
}

#[test]
fn struct_field_destructuring_disambiguated_from_maps_and_blocks() {
    let stmts = first_fn_stmts(
        r#"
def destr(cfg: Config, u: User)
  { host, port } = cfg
  { host: h, port } = cfg
  User { name, age: a } = u
  m = { "host" => host }
  User { puts it }
end
"#,
    );
    assert!(matches!(
        &stmts[0].kind,
        StmtKind::Assign {
            target: AssignTarget::StructFields(fs),
            op: AssignOp::Assign,
            ..
        } if fs == &[("host".to_string(), "host".to_string()), ("port".to_string(), "port".to_string())]
    ));
    assert!(matches!(
        &stmts[1].kind,
        StmtKind::Assign {
            target: AssignTarget::StructFields(fs),
            ..
        } if fs == &[("host".to_string(), "h".to_string()), ("port".to_string(), "port".to_string())]
    ));
    assert!(matches!(
        &stmts[2].kind,
        StmtKind::Assign {
            target: AssignTarget::StructFields(fs),
            ..
        } if fs == &[("name".to_string(), "name".to_string()), ("age".to_string(), "a".to_string())]
    ));
    assert!(matches!(
        &stmts[3].kind,
        StmtKind::Assign {
            value: Expr { kind: ExprKind::MapLit(e), .. },
            ..
        } if e.len() == 1
    ));
    assert!(matches!(
        &stmts[4].kind,
        StmtKind::Expr(Expr {
            kind: ExprKind::Call { block: Some(b), .. },
            ..
        }) if b.params == ["it"]
    ));
}

#[test]
fn array_spread_and_exclusive_ranges_coexist() {
    let stmts = first_fn_stmts(
        r#"
def spreads(a: Array[Int64], b: Array[Int64], x: Int64)
  c = [...a, x, ...b]
  d = [0...10]
  e = a[...5]
  f = b.map { [...it, 0] }
end
"#,
    );
    match &stmts[0].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::ArrayLit(elems) => {
                assert_eq!(elems.len(), 3);
                assert!(matches!(&elems[0].kind, ExprKind::Spread(e) if matches!(&e.kind, ExprKind::Ident(s) if s == "a")));
                assert!(matches!(&elems[1].kind, ExprKind::Ident(s) if s == "x"));
                assert!(matches!(&elems[2].kind, ExprKind::Spread(e) if matches!(&e.kind, ExprKind::Ident(s) if s == "b")));
            }
            other => panic!("expected ArrayLit, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
    // `[0...10]` is an array containing a single exclusive Range
    match &stmts[1].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::ArrayLit(elems) => {
                assert_eq!(elems.len(), 1);
                assert!(matches!(
                    &elems[0].kind,
                    ExprKind::Range {
                        start: Some(_),
                        end: Some(_),
                        inclusive: false
                    }
                ));
            }
            other => panic!("expected ArrayLit with Range, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
    // `a[...5]` still parses as prefix exclusive Range index
    match &stmts[2].kind {
        StmtKind::Assign { value, .. } => {
            assert!(matches!(
                &value.kind,
                ExprKind::Index { index, .. }
                    if matches!(&index.kind, ExprKind::Range { start: None, end: Some(_), inclusive: false })
            ));
        }
        other => panic!("expected Assign, got {other:?}"),
    }
    // `b.map { [...it, 0] }` detects implicit `it` inside `Spread`
    match &stmts[3].kind {
        StmtKind::Assign { value, .. } => {
            assert!(matches!(
                &value.kind,
                ExprKind::Call { block: Some(blk), .. } if blk.params == ["it"]
            ));
        }
        other => panic!("expected Assign, got {other:?}"),
    }
}

#[test]
fn raw_strings_parse_as_string_lit() {
    let stmts = first_fn_stmts(
        r###"
def raw_demo(r: Int64) -> String
  a = r"C:\path\n#{r}"
  b = r#"quote "here" #{r}"#
  c = r + 1
  b
end
"###,
    );
    assert!(matches!(
        &stmts[0].kind,
        StmtKind::Assign {
            value: Expr { kind: ExprKind::StringLit(s), .. },
            ..
        } if s == r"C:\path\n#{r}"
    ));
    assert!(matches!(
        &stmts[1].kind,
        StmtKind::Assign {
            value: Expr { kind: ExprKind::StringLit(s), .. },
            ..
        } if s == r#"quote "here" #{r}"#
    ));
    assert!(matches!(
        &stmts[2].kind,
        StmtKind::Assign {
            value: Expr { kind: ExprKind::Binary { op: BinOp::Add, .. }, .. },
            ..
        }
    ));
}

#[test]
fn generic_param_multi_trait_bounds_are_separate_bounds() {
    let f = first_fn(
        r#"
def uniq[T: Hashable + Equatable](arr: Array[T]) -> Array[T]
  arr
end
"#,
    );
    assert_eq!(f.generics.len(), 1);
    match &f.generics[0] {
        GenericParam::Type { name, bounds, .. } => {
            assert_eq!(name, "T");
            assert_eq!(bounds.len(), 2, "expected 2 separate bounds, got {bounds:?}");
            assert!(matches!(&bounds[0].kind, TypeKind::Named { path, .. } if path == &["Hashable"]));
            assert!(matches!(&bounds[1].kind, TypeKind::Named { path, .. } if path == &["Equatable"]));
        }
        other => panic!("expected GenericParam::Type, got {other:?}"),
    }
}

#[test]
fn bare_return_before_else_elsif_when_and_or_return_guard() {
    let stmts = first_fn_stmts(
        r#"
def early(c: Bool, n: Int64, opt: Option[Int64])
  if c then return else puts("ok") end
  case n
  when 1 then return
  when _ then puts("other")
  end
  _x = opt or return if c
end
"#,
    );
    assert_eq!(stmts.len(), 3);
}

#[test]
fn generic_method_and_module_qualified_calls_and_block_merge() {
    let stmts = first_fn_stmts(
        r#"
def gen(m: Mod)
  a = m.id[Int64](42)
  b = Mod::id[Int64](42)
  c = Mod::Array[UInt8].new()
  d = collect[Int64] { it + 1 }
  e = pair[(Int64, StrView)]((1, "a"))
  _all = (a, b, c, d, e)
end
"#,
    );
    // a = m.id[Int64](42) -> Call with type_args.len() == 1 and args.len() == 1
    match &stmts[0].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::Call {
                callee,
                type_args,
                args,
                ..
            } => {
                assert!(matches!(&callee.kind, ExprKind::FieldAccess { field, .. } if field == "id"));
                assert_eq!(type_args.len(), 1);
                assert_eq!(args.len(), 1);
            }
            other => panic!("expected generic method Call, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
    // d = collect[Int64] { it + 1 } -> single Call with both type_args and block
    match &stmts[3].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::Call {
                type_args,
                block: Some(_),
                ..
            } => {
                assert_eq!(type_args.len(), 1);
            }
            other => panic!("expected generic Call with merged block, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
}

#[test]
fn struct_field_named_invariant_and_abstract_contract_methods_and_paren_pattern() {
    let prog = parse_str(
        r#"
struct Check
  invariant: Bool
  invariant @invariant
end

trait Spec
  def a(x: Int64) -> Int64
requires x > 0
  def b(y: Int64) -> Int64
end

def pat(x: Int64) -> Int64
  match x
  when (y) then y
  end
end
"#,
    )
    .expect("should parse invariant field, abstract contract method, and parenthesized pattern");
    assert_eq!(prog.items.len(), 3);
    match &prog.items[0].kind {
        ItemKind::Struct(s) => {
            assert_eq!(s.fields.len(), 1);
            assert_eq!(s.fields[0].name, "invariant");
            assert_eq!(s.invariants.len(), 1);
        }
        other => panic!("expected Struct, got {other:?}"),
    }
    match &prog.items[1].kind {
        ItemKind::Trait(t) => {
            assert_eq!(t.methods.len(), 2);
            assert!(t.methods[0].body.is_none());
            assert_eq!(t.methods[0].contracts.len(), 1);
            assert!(t.methods[1].body.is_none());
        }
        other => panic!("expected Trait, got {other:?}"),
    }
    match &prog.items[2].kind {
        ItemKind::Fn(f) => {
            let FnBody::Block(stmts) = f.body.as_ref().unwrap() else {
                panic!("expected block");
            };
            match &stmts[0].kind {
                StmtKind::Expr(Expr {
                    kind: ExprKind::Match { arms, .. },
                    ..
                }) => {
                    assert!(
                        matches!(&arms[0].pattern, Pattern::Ident(n) if n == "y"),
                        "expected unwrapped Pattern::Ident, got {:?}",
                        arms[0].pattern
                    );
                }
                other => panic!("expected Match, got {other:?}"),
            }
        }
        other => panic!("expected Fn, got {other:?}"),
    }
}

#[test]
fn sum_type_in_type_args_vs_const_expr() {
    let f = first_fn(
        r#"
def f(a: Array[Display + Eq], b: FixedArray[UInt8, N + 1]) -> Int64
  0
end
"#,
    );
    match &f.params[0] {
        Param::Regular { ty, .. } => match &ty.kind {
            TypeKind::Named { args, .. } => {
                assert!(matches!(
                    &args[0],
                    TypeArg::Type(TypeExpr {
                        kind: TypeKind::Sum(parts),
                        ..
                    }) if parts.len() == 2
                ));
            }
            other => panic!("expected Named, got {other:?}"),
        },
        other => panic!("expected Regular, got {other:?}"),
    }
    match &f.params[1] {
        Param::Regular { ty, .. } => match &ty.kind {
            TypeKind::Named { args, .. } => {
                assert!(matches!(&args[1], TypeArg::ConstExpr(_)));
            }
            other => panic!("expected Named, got {other:?}"),
        },
        other => panic!("expected Regular, got {other:?}"),
    }
}

#[test]
fn parses_structured_cfg_attributes_across_items_methods_imports_and_stmts() {
    let src = r#"
module CfgParseTest

#[cfg(unix)]
import std.os.sys

#[cfg(all(os = "linux", arch = "x86_64", not(no_alloc)))]
const MAGIC: Int64 = 42

#[cfg(any(os = "linux", os = "macos"))]
struct PlatformFd
  #[cfg(unix)]
  fd: Int32
  #[cfg(windows)]
  handle: Int64
end

#[cfg(windows)]
extern_spec("ws2_32", link: "ws2_32")
  def closesocket(s: Int64) -> Int32
end

extern_spec("dm_rt")
  def dm_common() -> Int32
  #[cfg(unix)]
  def dm_posix_only() -> Int32
  #[cfg(windows)]
  def dm_win_only() -> Int32
end

impl PlatformFd
  #[cfg(unix)]
  def close_it -> Int32
@fd
  end

  #[cfg(not(unix))]
  def close_it -> Int32
0_i32
  end
end

extend Int64
  #[cfg(family = "unix")]
  def plat_tag -> Int64
1
  end
end

def pick_sep -> StrView
  #[cfg(windows)]
  return "\\"
  #[cfg(not(windows))]
  return "/"
end
"#;
    let prog = parse_str(src).expect("should parse all #[cfg(...)] constructs");
    assert_eq!(prog.directives.len(), 1);
    assert_eq!(prog.directives[0].attrs().len(), 1);
    assert_eq!(
        prog.directives[0].attrs()[0].cfg,
        Some(CfgPredicate::Flag("unix".into()))
    );

    // Const has all(os="linux", arch="x86_64", not(no_alloc))
    assert_eq!(
        prog.items[0].attrs[0].cfg,
        Some(CfgPredicate::All(vec![
            CfgPredicate::KeyValue {
                key: "os".into(),
                value: "linux".into()
            },
            CfgPredicate::KeyValue {
                key: "arch".into(),
                value: "x86_64".into()
            },
            CfgPredicate::Not(Box::new(CfgPredicate::Flag("no_alloc".into()))),
        ]))
    );

    // extern_spec("dm_rt") has 3 abstract methods with individual #[cfg] attrs
    let dm_rt = prog
        .items
        .iter()
        .find_map(|i| match &i.kind {
            ItemKind::ExternSpec(es) if es.lib_name == "dm_rt" => Some(es),
            _ => None,
        })
        .expect("dm_rt extern_spec");
    assert_eq!(dm_rt.methods.len(), 3);
    assert!(dm_rt.methods[0].attrs.is_empty());
    assert_eq!(
        dm_rt.methods[1].attrs[0].cfg,
        Some(CfgPredicate::Flag("unix".into()))
    );
    assert_eq!(
        dm_rt.methods[2].attrs[0].cfg,
        Some(CfgPredicate::Flag("windows".into()))
    );

    // pick_sep has 2 statements with #[cfg] attrs
    let pick_sep = prog
        .items
        .iter()
        .find_map(|i| match &i.kind {
            ItemKind::Fn(f) if f.name == "pick_sep" => Some(f),
            _ => None,
        })
        .expect("pick_sep");
    let FnBody::Block(stmts) = pick_sep.body.as_ref().unwrap() else {
        panic!("expected block");
    };
    assert_eq!(stmts.len(), 2);
    assert_eq!(
        stmts[0].attrs[0].cfg,
        Some(CfgPredicate::Flag("windows".into()))
    );
    assert_eq!(
        stmts[1].attrs[0].cfg,
        Some(CfgPredicate::Not(Box::new(CfgPredicate::Flag(
            "windows".into()
        ))))
    );
}

#[test]
fn rejects_malformed_cfg_predicates() {
    assert!(parse_str("#[cfg]\ndef f -> Int64\n  1\nend\n").is_err());
    assert!(parse_str("#[cfg()]\ndef f -> Int64\n  1\nend\n").is_err());
    assert!(parse_str("#[cfg(not(unix, windows))]\ndef f -> Int64\n  1\nend\n").is_err());
    assert!(parse_str("#[cfg(os = 123)]\ndef f -> Int64\n  1\nend\n").is_err());
    assert!(parse_str("#[cfg(foo(unix))]\ndef f -> Int64\n  1\nend\n").is_err());
}

#[test]
fn parses_fn_types_lambdas_and_mem_size_of() {
    let src = r#"
module FnAndMemParse

struct Route
  handler: Fn(Int64, Int64) -> Int64
  alt: (Int64) -> Bool
  ffi_cb: FnPtr(RawPtr) -> Int32
  thunk: Fn() -> Int64
end

def apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64
  g = || 42
  h = |a: Int64, b: Int64| -> Int64 do
s = a + b
s
  end
  sz = Mem.size_of[Route]()
  al = Mem.align_of[Route]()
  f(x) + g() + h(1, 2) + sz.to_i64 + al.to_i64
end
"#;
    let prog = parse_str(src).expect("should parse Fn types, lambdas, and Mem.size_of[T]()");
    let ItemKind::Struct(st) = &prog.items[0].kind else {
        panic!("expected struct");
    };
    assert!(matches!(&st.fields[0].ty.kind, TypeKind::Fn { params, .. } if params.len() == 2));
    assert!(matches!(&st.fields[1].ty.kind, TypeKind::Fn { params, .. } if params.len() == 1));
    assert!(matches!(&st.fields[2].ty.kind, TypeKind::Fn { params, .. } if params.len() == 1));
    assert!(matches!(&st.fields[3].ty.kind, TypeKind::Fn { params, .. } if params.is_empty()));
}

#[test]
fn parser_review_regressions() {
    // 1. Grouped assignment `(x = 5)` must error rather than silently compiling as `x == 5`
    assert!(parse_str("def f(x: Int64) -> Bool\n  (x = 5)\nend\n").is_err());

    // 2. Uppercase constant indexing `TABLE[0]` and `TABLE[i + 1]` must parse as Index
    let prog = parse_str("def f(i: Int64) -> Int64\n  a = TABLE[0]\n  b = TABLE[i + 1]\n  a + b\nend\n")
        .expect("uppercase indexing should parse");
    let ItemKind::Fn(f) = &prog.items[0].kind else { panic!() };
    let Some(FnBody::Block(stmts)) = &f.body else { panic!() };
    assert!(matches!(
        &stmts[0].kind,
        StmtKind::Assign { value: Expr { kind: ExprKind::Index { .. }, .. }, .. }
    ));
    assert!(matches!(
        &stmts[1].kind,
        StmtKind::Assign { value: Expr { kind: ExprKind::Index { .. }, .. }, .. }
    ));

    // 3. Last abstract trait method with contract and no `end` must not steal trait `end`
    let tprog = parse_str("trait Spec\n  def a(x: Int64) -> Int64\n    requires x > 0\nend\n")
        .expect("last abstract method with contract should parse");
    let ItemKind::Trait(tr) = &tprog.items[0].kind else { panic!() };
    assert_eq!(tr.methods.len(), 1);
    assert!(tr.methods[0].body.is_none());

    // 4. Command calls with `-1` and `[1, 2]`
    let cprog = parse_str("def main -> Int64\n  puts -1\n  puts [1, 2]\n  0\nend\n")
        .expect("puts -1 and puts [1, 2] should parse");
    let ItemKind::Fn(cf) = &cprog.items[0].kind else { panic!() };
    let Some(FnBody::Block(cstmts)) = &cf.body else { panic!() };
    assert!(matches!(&cstmts[0].kind, StmtKind::Expr(Expr { kind: ExprKind::Call { .. }, .. })));
    assert!(matches!(&cstmts[1].kind, StmtKind::Expr(Expr { kind: ExprKind::Call { .. }, .. })));

    // 5. Contextual `trusted` and `forall` as ordinary variables
    parse_str("def f(trusted: Int64, forall: Int64) -> Int64\n  trusted + forall\nend\n")
        .expect("trusted and forall as variable names should parse");

    // 6. Parenthesized and shift const type args
    parse_str("struct Buf\n  a: FixedArray[UInt8, (4 + 4) * 2]\n  b: FixedArray[UInt8, 1 << 4]\nend\n")
        .expect("complex const type args should parse");

    // 7. Module-qualified type args in `Array[mod.Type].new` (Infinibay/Hyperion regression)
    let mprog = parse_str(
        "def f -> Int64\n  a = Array[kvm_abi.KvmCpuidEntry2].new\n  b = Array[vmm.VmConfig].with_capacity(4)\n  c = TABLE[obj.field]\n  0\nend\n",
    )
    .expect("module-qualified Array[mod.Type].new should parse");
    let ItemKind::Fn(mf) = &mprog.items[0].kind else { panic!() };
    let Some(FnBody::Block(mstmts)) = &mf.body else { panic!() };
    // `Array[kvm_abi.KvmCpuidEntry2].new` -> FieldAccess { base: Call { type_args: [Named(["kvm_abi", "KvmCpuidEntry2"])] }, field: "new" }
    assert!(matches!(
        &mstmts[0].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::FieldAccess {
                    base,
                    field,
                    ..
                },
                ..
            },
            ..
        } if field == "new" && matches!(&base.kind, ExprKind::Call { type_args, .. } if type_args.len() == 1)
    ));
    // `TABLE[obj.field]` stays Index (all-lowercase field segment)
    assert!(matches!(
        &mstmts[2].kind,
        StmtKind::Assign { value: Expr { kind: ExprKind::Index { .. }, .. }, .. }
    ));

    // 8. `#[repr(C, align(16))]`, `#[multiversion(...)]`, `saturating do`, and `dispatch cpu`
    let hprog = parse_str(
        "#[repr(C, align(16))]\nstruct Tagged\n  ptr: RawPtr\n  gen: UInt64\nend\n\n#[multiversion(\"x86_64:avx2,fma\", \"aarch64:neon\")]\ndef demo(a: UInt8, b: UInt8) -> UInt8\n  s = saturating do\n    a + b\n  end\n  dispatch cpu\n    when x86_64(\"sse4.2\")\n      s\n    when aarch64(\"crc\")\n      s\n    else\n      s\n  end\nend\n",
    )
    .expect("align, multiversion, saturating, and dispatch cpu should parse");
    assert_eq!(attr_explicit_align(&hprog.items[0].attrs), Some(16));
    assert_eq!(hprog.items[1].attrs[0].name, "multiversion");
    assert_eq!(hprog.items[1].attrs[0].args.len(), 2);
}

#[test]
fn regression_61_nesting_depth_guard_and_module_qualified_patterns_and_generics() {
    // #61.1: Must return a clean diagnostic (never stack-overflow) even on a 2 MiB stack.
    let handle = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            let cases = [
                format!("def f -> Int64\n  {}1{}\nend\n", "(".repeat(256), ")".repeat(256)),
                format!("def f -> Int64\n  x = {}1{}\n  0\nend\n", "[".repeat(200), "]".repeat(200)),
                format!(
                    "def f -> Int64\n  {}1{}\nend\n",
                    "if true then ".repeat(150),
                    " else 0 end".repeat(150)
                ),
                format!(
                    "def f -> Int64\n  {}1\n{}\nend\n",
                    "match 1\nwhen 1 then\n".repeat(150),
                    "when _ then 0\nend\n".repeat(150)
                ),
                format!("def f -> Bool\n  {}true\nend\n", "!".repeat(256)),
                format!(
                    "def f(x: {}Int64{}) -> Int64\n  0\nend\n",
                    "Option[".repeat(200),
                    "]".repeat(200)
                ),
                format!(
                    "def f(x: Int64) -> Int64\n  match x\n    when {}v{} then 1\n    when _ then 0\n  end\nend\n",
                    "Some(".repeat(200),
                    ")".repeat(200)
                ),
                format!(
                    "def f -> Int64\n{}  0\n{}\nend\n",
                    "while false\n".repeat(150),
                    "end\n".repeat(150)
                ),
                format!(
                    "def f -> Int64\n{}  0\n{}\nend\n",
                    "for i in 0..1\n".repeat(150),
                    "end\n".repeat(150)
                ),
                format!(
                    "def f -> Int64\n{}  0\n{}\nend\n",
                    "defer do\n".repeat(150),
                    "end\n".repeat(150)
                ),
                format!(
                    "def f -> Int64\n{}  0\n{}\nend\n",
                    "proof do\n".repeat(150),
                    "end\n".repeat(150)
                ),
            ];
            for (i, src) in cases.iter().enumerate() {
                let err = parse_str(src).expect_err(&format!("case {i} must reject excessive nesting"));
                assert!(
                    err.iter().any(|d| d.message.contains("maximum nesting depth")),
                    "case {i} expected nesting depth error, got {err:?}"
                );
            }
        })
        .expect("spawn 2 MiB stack thread");
    handle.join().expect("2 MiB stack thread must not overflow");

    // #61.2: Module-qualified enum variant patterns `base.Mode::Fast` and `base.Mode::Safe(k)`.
    let p = parse_str(
        "def score(m: base.Mode) -> Int64\n  match m\n    when base.Mode::Fast then 10\n    when base.Mode::Safe(k) then 100 + k\n  end\nend\n",
    )
    .expect("module-qualified enum patterns must parse");
    let ItemKind::Fn(f) = &p.items[0].kind else { panic!() };
    let Some(FnBody::Block(stmts)) = &f.body else { panic!() };
    let StmtKind::Expr(Expr { kind: ExprKind::Match { arms, .. }, .. }) = &stmts[0].kind else { panic!() };
    assert!(matches!(&arms[0].pattern, Pattern::Variant { path, args } if path == &["base", "Mode", "Fast"] && args.is_empty()));
    assert!(matches!(&arms[1].pattern, Pattern::Variant { path, args } if path == &["base", "Mode", "Safe"] && args.len() == 1));

    // #61.3: Module-qualified multi-arg generic constructor `mod_types.Pair[mod_types.Entry, mod_types.State].new(...)`.
    let p3 = parse_str(
        "def mk(a: mod_types.Entry, b: mod_types.State)\n  p = mod_types.Pair[mod_types.Entry, mod_types.State].new(first: a, second: b)\n  p\nend\n",
    )
    .expect("module-qualified generic struct constructor must parse");
    let ItemKind::Fn(f3) = &p3.items[0].kind else { panic!() };
    let Some(FnBody::Block(stmts3)) = &f3.body else { panic!() };
    assert!(matches!(
        &stmts3[0].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::Call { callee, args, .. },
                ..
            },
            ..
        } if args.len() == 2 && matches!(
            &callee.kind,
            ExprKind::FieldAccess { base, field, .. } if field == "new" && matches!(
                &base.kind,
                ExprKind::Call { type_args, .. } if type_args.len() == 2
            )
        )
    ));
}

#[test]
fn parses_factory_dsl_method_refs_and_rspec_specs() {
    let src = r#"
module FactoryMockParseSpec

factory User do
  sequence(:id) { |n| n }
  sequence(:email) { |n| "user#{n}@example.com" }
  name   "Alice"
  role   Role::Member
  active true
  tags   []

  transient do
domain "example.com"
tag_count 0
  end

  trait :admin do
role Role::Admin
name "Admin"
  end

  trait :with_tags do
after_build do |mut u, ctx|
  i = 0
  while i < ctx.tag_count
    u.tags.push!("tag-#{i}")
    i += 1
  end
end
  end

  org { Factory.build(Org) }
  after_build { |mut u| u.normalize! }
end

factory :super_admin, User, parent: User do
  role Role::SuperAdmin
  active true
end

describe "VmLifecycle" do
  it "handles mocks and factories" do
allow(kvm_abi.open_rw).with("/dev/kvm").to_return(-13_i32)
allow(VirtioBlk#process_queue!).to_return(1_u32)
allow(PciBus#ecam_read).to_call { |self_bus, addr, len|
  addr == 0xE000_0000_u64 ? 1_u64 : 2_u64
}
spy(AhciController#mmio_write!)
expect_call(AhciController#mmio_write!).with(0xC002_0004_u64, 4_u32, any_arg).once
expect_no_call(kvm_abi.unlink_path)
store = mock(BlockStore) do |m|
  m.allow(:sector_size).to_return(512_u64)
  m.expect(:read_sector).with(0_u64).once.and_return(Ok(fake_bytes))
  m.expect(:flush!).never
end
u2 = Factory.build(User, :admin, name: "Andres", domain: "infinibay.io")
u3 = User.factory(:admin, name: "Andres")
expect(u2.name).to_eq("Andres")
  end
end
"#;
    let prog = parse_str(src).expect("full Factory + Mock + RSpec syntax must parse");
    assert!(matches!(&prog.items[0].kind, ItemKind::Factory(f) if f.name == "User" && f.traits.len() == 2 && f.transients.len() == 2 && f.after_build.len() == 1));
    assert!(matches!(&prog.items[1].kind, ItemKind::Factory(f) if f.name == "super_admin" && f.is_alias && f.target_struct == "User" && f.parent.as_deref() == Some("User")));
    assert!(matches!(&prog.items[2].kind, ItemKind::Fn(f) if f.name == "main"));
}

#[test]
fn parses_extended_extern_spec_ownership_allocator_sandbox_and_safe_def() {
    let src = r#"
module FfiOwnershipParse

extern_spec("libc", allocator: :libc)
  safe def c_abs(x: Int32) -> Int32 as "abs"
  def c_strlen(borrows s: CStr) -> Size as "strlen"
  def c_snprintf(borrows_mut buf: RawPtr, cap: Size, borrows fmt: CStr) -> Int32 as "snprintf"
  def c_strdup(borrows s: CStr) -> returns_owned(allocator: :libc, nullable: true) RawPtr as "strdup"
  def c_free(consumes(allocator: :libc) p: RawPtr) as "free"
end

extern_spec("sqlite3", link: "sqlite3", allocator: :custom(free: "sqlite3_free"))
  def open_v2(
    borrows filename: CStr,
    out_owned(non_null, destructor: "sqlite3_close_v2") mut db: RawPtr
  ) -> Int32 as "sqlite3_open_v2"
  def errmsg(borrows db: RawPtr) -> borrows_from(db) CStr as "sqlite3_errmsg"
  def libversion -> borrows_static CStr as "sqlite3_libversion"
end

extern_spec("webp", sandbox: :process)
  def decode(borrows data: Bytes) -> Int32
end

#[extern_c(no_unwind)]
pub trusted def raw_callback(out_static mut out: RawPtr) -> Int32
  0_i32
end
"#;
    let prog = parse_str(src).expect("extended extern_spec ownership syntax must parse");
    let ItemKind::ExternSpec(libc_es) = &prog.items[0].kind else {
        panic!("expected libc extern_spec");
    };
    assert_eq!(libc_es.allocator, ExternAllocator::Libc);
    assert_eq!(libc_es.sandbox, ExternSandbox::None);
    assert_eq!(libc_es.methods.len(), 5);
    assert!(libc_es.methods[0].modifiers.is_safe);
    assert!(matches!(
        &libc_es.methods[3].ret.as_ref().unwrap().ffi_ownership,
        Some(FfiReturnOwnership::ReturnsOwned {
            allocator: Some(ExternAllocator::Libc),
            destructor: None,
            nullable: true,
        })
    ));
    assert!(matches!(
        &libc_es.methods[4].params[0],
        Param::Regular {
            mode: ParamMode::Take,
            ffi_ownership: Some(FfiParamOwnership::Consumes {
                allocator: Some(ExternAllocator::Libc)
            }),
            ..
        }
    ));

    let ItemKind::ExternSpec(sql_es) = &prog.items[1].kind else {
        panic!("expected sqlite3 extern_spec");
    };
    assert_eq!(
        sql_es.allocator,
        ExternAllocator::Custom {
            free_sym: Some("sqlite3_free".to_string())
        }
    );
    assert!(matches!(
        &sql_es.methods[0].params[1],
        Param::Regular {
            mode: ParamMode::Mut,
            ffi_ownership: Some(FfiParamOwnership::OutOwned {
                non_null: true,
                destructor: Some(d),
                ..
            }),
            ..
        } if d == "sqlite3_close_v2"
    ));
    assert!(matches!(
        &sql_es.methods[1].ret.as_ref().unwrap().ffi_ownership,
        Some(FfiReturnOwnership::BorrowsFrom { param }) if param == "db"
    ));
    assert_eq!(
        sql_es.methods[2].ret.as_ref().unwrap().ffi_ownership,
        Some(FfiReturnOwnership::BorrowsStatic)
    );

    let ItemKind::ExternSpec(webp_es) = &prog.items[2].kind else {
        panic!("expected webp extern_spec");
    };
    assert_eq!(webp_es.sandbox, ExternSandbox::Process);

    let ItemKind::Fn(cb) = &prog.items[3].kind else {
        panic!("expected callback fn");
    };
    assert!(cb.modifiers.is_pub);
    assert_eq!(cb.modifiers.trusted_reason.as_deref(), Some(""));
    assert!(prog.items[3]
        .attrs
        .iter()
        .any(|a| a.name == "extern_c" && a.args == vec!["no_unwind"]));
}

#[test]
fn parser_diagnostics_use_human_token_names_and_helpful_mut_local_hint() {
    // 1. No raw Debug token names (`KwEnd`, `Comma`, `Ident(...)`, `Eof`) in parse errors
    let bad_tok = "def f(a: Int64, ) -> Int64\n  if true\n    1\n";
    let errs = parse_str(bad_tok).expect_err("unclosed if must fail");
    let joined: String = errs.iter().map(|e| e.message.clone()).collect::<Vec<_>>().join("\n");
    assert!(!joined.contains("KwEnd") && !joined.contains("Eof"), "raw debug token leaked: {joined}");

    // 2. Rust-style `mut x: UInt64 = 100` and `mut y = 10` parse cleanly with W0001 warning + FixIt
    let warn_mut = "def f -> UInt64\n  mut x: UInt64 = 100_u64\n  mut y = 10_u64\n  x + y\nend\n";
    let (_prog, warns) = crate::parse_str_with_warnings(warn_mut)
        .expect("`mut` local declarations should parse with W0001 warnings");
    assert_eq!(warns.len(), 2, "expected 2 W0001 warnings, got: {warns:?}");
    assert!(warns.iter().all(|w| w.is_warning() && w.code.as_deref() == Some("W0001")));
    assert!(warns.iter().all(|w| w.fix_its.len() == 1 && w.fix_its[0].replacement.is_empty()));

    // 2b. Error recovery inside a function body does NOT cascade into top-level errors!
    let single_bad_stmt = "def f -> Int64\n  let x = 1\n  y = 2\n  y + 3\nend\n";
    let errs = parse_str(single_bad_stmt).expect_err("`let x = 1` must fail");
    assert_eq!(
        errs.len(),
        1,
        "error recovery in parse_block_until_end must emit 1 error (no cascade), got: {errs:?}"
    );
    assert_eq!(errs[0].code.as_deref(), Some("P0002"));

    // 3. `let x = 1` / `var x = 1` -> P0002
    let bad_let = "def f -> Int64\n  let x = 1\n  x\nend\n";
    let errs = parse_str(bad_let).expect_err("`let x = 1` must fail with P0002");
    assert_eq!(errs[0].code.as_deref(), Some("P0002"));
    assert!(errs[0].helps.iter().any(|h| h.contains("x = ...")), "{errs:?}");

    // 4. `fn foo` -> P0003
    let bad_fn = "fn foo(x: Int64) -> Int64\n  x\nend\n";
    let errs = parse_str(bad_fn).expect_err("`fn foo` must fail with P0003");
    assert_eq!(errs[0].code.as_deref(), Some("P0003"));
    assert!(errs[0].helps.iter().any(|h| h.contains("def foo")), "{errs:?}");

    // 5. Missing `end` -> P0004
    let bad_end = "def f -> Int64\n  1\n";
    let errs = parse_str(bad_end).expect_err("missing end must fail with P0004");
    assert_eq!(errs[0].code.as_deref(), Some("P0004"));
    assert!(!errs[0].helps.is_empty(), "{errs:?}");

    // 6. Angle-bracket generics `<T>` -> P0016
    let bad_gen = "struct Box<T>\n  v: T\nend\n";
    let errs = parse_str(bad_gen).expect_err("`struct Box<T>` must fail with P0016");
    assert_eq!(errs[0].code.as_deref(), Some("P0016"));
    assert!(errs[0].helps.iter().any(|h| h.contains("struct Box[T]")), "{errs:?}");

    let bad_ty_gen = "def f(a: Array<Int64>) -> Int64\n  0\nend\n";
    let errs = parse_str(bad_ty_gen).expect_err("`Array<Int64>` must fail with P0016");
    assert_eq!(errs[0].code.as_deref(), Some("P0016"));
    assert!(errs[0].helps.iter().any(|h| h.contains("Array[Int64]")), "{errs:?}");

    // 7. JS/TS `===` -> P0020
    let bad_eq = "def f(a: Int64, b: Int64) -> Bool\n  a === b\nend\n";
    let errs = parse_str(bad_eq).expect_err("`a === b` must fail with P0020");
    assert_eq!(errs[0].code.as_deref(), Some("P0020"));
    assert!(errs[0].helps.iter().any(|h| h.contains("replace `===` with `==`")), "{errs:?}");
}

#[test]
fn parses_while_pattern_binding_desugaring() {
    let src = r#"
def drain(mut xs: Array[Int64]) -> Int64
  total = 0
  while Some(v) = xs.pop!
    total += v
  end
  total
end
"#;
    let prog = parse_str(src).expect("`while Some(v) = expr` must parse and desugar");
    let ItemKind::Fn(f) = &prog.items[0].kind else {
        panic!("expected fn");
    };
    let Some(FnBody::Block(stmts)) = &f.body else {
        panic!("expected block body");
    };
    assert!(
        matches!(
            &stmts[1].kind,
            StmtKind::While {
                cond: Expr { kind: ExprKind::BoolLit(true), .. },
                body,
                ..
            } if body.len() == 1 && matches!(
                &body[0].kind,
                StmtKind::Expr(Expr { kind: ExprKind::Match { arms, .. }, .. }) if arms.len() == 2
            )
        ),
        "expected desugared `while true; match ... when Some(v) => ... when _ => break end; end`, got: {:?}",
        stmts[1].kind
    );
}
