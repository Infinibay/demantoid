use std::path::PathBuf;

use demantoid_ast::*;

use super::{examples_dir, first_fn, first_fn_stmts};
use crate::parse_str;

#[test]
fn parses_all_six_example_files() {
    let dir = examples_dir();
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .expect("examples directory should exist")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "dm"))
        .collect();
    entries.sort();

    assert!(entries.len() >= 6, "expected at least 6 .dm example files, found {}", entries.len());

    for path in entries {
        let src = std::fs::read_to_string(&path).expect("failed to read example");
        let name = path.file_name().unwrap().to_string_lossy();
        match parse_str(&src) {
            Ok(program) => {
                let s = program.summarize();
                assert!(s.module.is_some(), "{name} should declare a module");
                assert!(s.fns > 0, "{name} should contain functions");
            }
            Err(errs) => {
                let rendered: Vec<_> = errs.iter().map(|e| e.render(&name, &src)).collect();
                panic!("Failed to parse {name}:\n{}", rendered.join("\n\n"));
            }
        }
    }
}

#[test]
fn distinguishes_predicate_suffix_and_optional_type() {
    let src = r#"
module Sanity
def check(x: StrView?) -> Bool
  x&.empty? ?? true
end
"#;
    let prog = parse_str(src).expect("should parse cleanly");
    assert_eq!(prog.summarize().fns, 1);
}

#[test]
fn parses_nested_string_interpolation() {
    let src = r#"
module Interp
def greet(name: StrView, count: Int64) -> String
  "Hello #{name.take_chars(10)} (#{count + 1})"
end
"#;
    let prog = parse_str(src).expect("should parse interpolated string");
    assert_eq!(prog.summarize().fns, 1);
}

#[test]
fn reports_diagnostic_with_line_and_column() {
    let src = "module Bad\ndef broken(x: )\n";
    let errs = parse_str(src).expect_err("should fail on missing parameter type");
    let rendered = errs[0].render("bad.dm", src);
    assert!(rendered.contains("bad.dm:2:"), "rendered:\n{rendered}");
}


#[test]
fn parses_all_workspace_dm_files_without_regressions() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let mut files = Vec::new();
    fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|e| e == "dm") {
                out.push(p);
            }
        }
    }
    for sub in ["examples", "std", "programs"] {
        walk(&root.join(sub), &mut files);
    }
    files.sort();
    assert!(files.len() >= 80, "expected >= 80 .dm files, found {}", files.len());
    for path in files {
        let src = std::fs::read_to_string(&path).expect("read .dm");
        if let Err(errs) = parse_str(&src) {
            let name = path.display().to_string();
            let rendered: Vec<_> = errs.iter().map(|e| e.render(&name, &src)).collect();
            panic!("Regression parsing {name}:\n{}", rendered.join("\n\n"));
        }
    }
}

#[test]
fn ternary_desugars_to_if_and_respects_predicates_and_symbols() {
    let stmts = first_fn_stmts(
        r#"
def t(a: Int64, b: Int64, ok: Bool, s: StrView?) -> Int64
  x = a < b ? a : b
  y = ok ? :yes : :no
  z = s&.empty? ? 0 : 1
  w = a ? b : ok ? 1 : 2
  x
end
"#,
    );
    // x = a < b ? a : b
    match &stmts[0].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                assert!(matches!(
                    cond.as_ref(),
                    IfCond::Expr(Expr {
                        kind: ExprKind::Binary { op: BinOp::Lt, .. },
                        ..
                    })
                ));
                assert_eq!(then_branch.len(), 1);
                assert!(elsifs.is_empty());
                assert_eq!(else_branch.as_ref().unwrap().len(), 1);
            }
            other => panic!("expected If, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
    // y = ok ? :yes : :no
    match &stmts[1].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::If {
                then_branch,
                else_branch,
                ..
            } => {
                assert!(matches!(
                    &then_branch[0].kind,
                    StmtKind::Expr(Expr {
                        kind: ExprKind::Symbol(s),
                        ..
                    }) if s == "yes"
                ));
                assert!(matches!(
                    &else_branch.as_ref().unwrap()[0].kind,
                    StmtKind::Expr(Expr {
                        kind: ExprKind::Symbol(s),
                        ..
                    }) if s == "no"
                ));
            }
            other => panic!("expected If, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
    // w = a ? b : (ok ? 1 : 2) (right-assoc)
    match &stmts[3].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::If { else_branch, .. } => {
                assert!(matches!(
                    &else_branch.as_ref().unwrap()[0].kind,
                    StmtKind::Expr(Expr {
                        kind: ExprKind::If { .. },
                        ..
                    })
                ));
            }
            other => panic!("expected right-assoc If, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
}

#[test]
fn chained_comparisons_desugar_to_logical_and() {
    let f = first_fn(
        r#"
verified def clamp_check(bits: Int64, lo: Int64, hi: Int64) -> Bool
  requires 0 <= bits <= 8
  lo <= bits < hi && bits == bits == bits
end
"#,
    );
    // requires 0 <= bits <= 8 -> (0 <= bits) && (bits <= 8)
    match &f.contracts[0].expr.kind {
        ExprKind::Binary {
            op: BinOp::And,
            left,
            right,
        } => {
            assert!(matches!(
                &left.kind,
                ExprKind::Binary { op: BinOp::Le, .. }
            ));
            assert!(matches!(
                &right.kind,
                ExprKind::Binary { op: BinOp::Le, .. }
            ));
        }
        other => panic!("expected desugared And chain, got {other:?}"),
    }
}

#[test]
fn case_is_alias_for_match_with_or_and_range_patterns() {
    let stmts = first_fn_stmts(
        r#"
def days(m: Int64) -> Int64
  case m
  when 4, 6, 9, 11 then 30
  when 0..9 then 1
  when 10..=20 then 2
  when 21...30 then 3
  when -5..-1 then -1
  when _ then 31
  end
end
"#,
    );
    match &stmts[0].kind {
        StmtKind::Expr(Expr {
            kind: ExprKind::Match { arms, .. },
            ..
        }) => {
            assert_eq!(arms.len(), 6);
            assert!(matches!(&arms[0].pattern, Pattern::Or(ps) if ps.len() == 4));
            assert!(matches!(
                &arms[1].pattern,
                Pattern::Range {
                    inclusive: true,
                    ..
                }
            ));
            assert!(matches!(
                &arms[2].pattern,
                Pattern::Range {
                    inclusive: true,
                    ..
                }
            ));
            assert!(matches!(
                &arms[3].pattern,
                Pattern::Range {
                    inclusive: false,
                    ..
                }
            ));
            assert!(matches!(
                &arms[4].pattern,
                Pattern::Range {
                    inclusive: true,
                    ..
                }
            ));
            assert!(matches!(&arms[5].pattern, Pattern::Wildcard));
        }
        other => panic!("expected Match from case, got {other:?}"),
    }
}

#[test]
fn named_argument_shorthand_desugars() {
    let stmts = first_fn_stmts(
        r#"
def mk(id: Int64, name: StrView, role: StrView) -> User
  User.new(id:, name:, role:, tag: :admin)
end
"#,
    );
    match &stmts[0].kind {
        StmtKind::Expr(Expr {
            kind: ExprKind::Call { args, .. },
            ..
        }) => {
            assert_eq!(args.len(), 4);
            assert_eq!(args[0].name.as_deref(), Some("id"));
            assert!(matches!(&args[0].value.kind, ExprKind::Ident(s) if s == "id"));
            assert_eq!(args[1].name.as_deref(), Some("name"));
            assert!(matches!(&args[1].value.kind, ExprKind::Ident(s) if s == "name"));
            assert_eq!(args[2].name.as_deref(), Some("role"));
            assert!(matches!(&args[2].value.kind, ExprKind::Ident(s) if s == "role"));
            assert_eq!(args[3].name.as_deref(), Some("tag"));
            assert!(matches!(&args[3].value.kind, ExprKind::Symbol(s) if s == "admin"));
        }
        other => panic!("expected Call, got {other:?}"),
    }
}

#[test]
fn pipeline_operator_desugars_left_associatively_with_low_precedence() {
    let stmts = first_fn_stmts(
        r#"
def pipe(x: Int64) -> Int64
  a = x |> f
  b = x |> f(1, 2)
  c = x |> mod.f(3)
  d = x ?? 0 |> f |> g(4)
  e = x
|> f
|> g(5)
  a
end
"#,
    );
    // x |> f -> f(x)
    match &stmts[0].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::Call { callee, args, .. } => {
                assert!(matches!(&callee.kind, ExprKind::Ident(s) if s == "f"));
                assert_eq!(args.len(), 1);
                assert!(matches!(&args[0].value.kind, ExprKind::Ident(s) if s == "x"));
            }
            other => panic!("expected Call, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
    // x |> f(1, 2) -> f(x, 1, 2)
    match &stmts[1].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::Call { args, .. } => {
                assert_eq!(args.len(), 3);
                assert!(matches!(&args[0].value.kind, ExprKind::Ident(s) if s == "x"));
            }
            other => panic!("expected Call, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
    // x |> mod.f(3) -> mod.f(x, 3)
    match &stmts[2].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::Call { callee, args, .. } => {
                assert!(matches!(
                    &callee.kind,
                    ExprKind::FieldAccess { field, .. } if field == "f"
                ));
                assert_eq!(args.len(), 2);
            }
            other => panic!("expected Call, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
    // x ?? 0 |> f |> g(4) -> g(f(x ?? 0), 4)
    match &stmts[3].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::Call { callee, args, .. } => {
                assert!(matches!(&callee.kind, ExprKind::Ident(s) if s == "g"));
                assert_eq!(args.len(), 2);
                match &args[0].value.kind {
                    ExprKind::Call {
                        callee: inner_c,
                        args: inner_a,
                        ..
                    } => {
                        assert!(matches!(&inner_c.kind, ExprKind::Ident(s) if s == "f"));
                        assert!(matches!(
                            &inner_a[0].value.kind,
                            ExprKind::Binary {
                                op: BinOp::Coalesce,
                                ..
                            }
                        ));
                    }
                    other => panic!("expected inner Call, got {other:?}"),
                }
            }
            other => panic!("expected outer Call, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
    // Multiline pipeline
    match &stmts[4].kind {
        StmtKind::Assign { value, .. } => {
            assert!(matches!(
                &value.kind,
                ExprKind::Call { callee, args, .. }
                    if matches!(&callee.kind, ExprKind::Ident(s) if s == "g") && args.len() == 2
            ));
        }
        other => panic!("expected Assign, got {other:?}"),
    }
}

#[test]
fn postfix_if_and_unless_on_general_stmts_and_control_flow() {
    let stmts = first_fn_stmts(
        r#"
def guards(ok: Bool, ready: Bool) -> Int64
  retries = 0
  retries += 1 if ok
  log.warn("x") unless ready
  return 0 if !ok
  retries
end
"#,
    );
    // retries += 1 if ok -> Expr(If { cond: ok, then_branch: [Assign(AddAssign)] })
    match &stmts[1].kind {
        StmtKind::Expr(Expr {
            kind:
                ExprKind::If {
                    cond,
                    then_branch,
                    else_branch,
                    ..
                },
            ..
        }) => {
            assert!(matches!(
                cond.as_ref(),
                IfCond::Expr(Expr {
                    kind: ExprKind::Ident(s),
                    ..
                }) if s == "ok"
            ));
            assert!(matches!(
                &then_branch[0].kind,
                StmtKind::Assign {
                    op: AssignOp::AddAssign,
                    ..
                }
            ));
            assert!(else_branch.is_none());
        }
        other => panic!("expected postfix If stmt, got {other:?}"),
    }
    // log.warn("x") unless ready -> Expr(If { cond: Not(ready), then_branch: [Call] })
    match &stmts[2].kind {
        StmtKind::Expr(Expr {
            kind: ExprKind::If { cond, .. },
            ..
        }) => {
            assert!(matches!(
                cond.as_ref(),
                IfCond::Expr(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        ..
                    },
                    ..
                })
            ));
        }
        other => panic!("expected postfix Unless stmt, got {other:?}"),
    }
    // return 0 if !ok stays StmtKind::Return with PostfixGuard
    assert!(matches!(
        &stmts[3].kind,
        StmtKind::Return {
            guard: Some(PostfixGuard::If(_)),
            ..
        }
    ));
}

#[test]
fn implicit_it_in_blocks_and_nested_shadowing() {
    let stmts = first_fn_stmts(
        r#"
def blocks(xs: Array[Int64])
  a = xs.select { it > 0 }
  b = xs.map do
it * 2
  end
  c = xs.each { puts "hi" }
  d = xs.map { |x| x + 1 }
  e = outer { xs.select { it > 0 } }
  f = matrix.map { it.select { it > 0 } }
end
"#,
    );
    let block_params = |stmt: &Stmt| -> Vec<String> {
        match &stmt.kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::Call { block: Some(b), .. } => b.params.clone(),
                other => panic!("expected Call with block, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
    };
    assert_eq!(block_params(&stmts[0]), vec!["it"]);
    assert_eq!(block_params(&stmts[1]), vec!["it"]);
    assert_eq!(block_params(&stmts[2]), Vec::<String>::new());
    assert_eq!(block_params(&stmts[3]), vec!["x"]);
    // outer block does NOT reference unbound `it` because inner block binds it
    assert_eq!(block_params(&stmts[4]), Vec::<String>::new());
    // matrix.map DOES reference unbound `it` via `it.select`
    assert_eq!(block_params(&stmts[5]), vec!["it"]);
}

#[test]
fn symbol_to_proc_desugars_to_block() {
    let stmts = first_fn_stmts(
        r#"
def names(users: Array[User])
  a = users.map(&:name)
  b = users.select(&:active?)
  c = users.each(&:reset!)
end
"#,
    );
    for (idx, expected_field) in [(0, "name"), (1, "active?"), (2, "reset!")] {
        match &stmts[idx].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::Call {
                    args,
                    block: Some(blk),
                    ..
                } => {
                    assert!(args.is_empty());
                    assert_eq!(blk.params, vec!["__it"]);
                    assert!(matches!(
                        &blk.body[0].kind,
                        StmtKind::Expr(Expr {
                            kind: ExprKind::FieldAccess { field, .. },
                            ..
                        }) if field == expected_field
                    ));
                }
                other => panic!("expected Call with desugared block, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
    }
    // Passing both `&:name` and a trailing block should error
    assert!(parse_str("def f(xs: Array[Int64])\n  xs.map(&:foo) { |x| x }\nend\n").is_err());
}

#[test]
fn inline_where_contracts_desugar_to_fn_contracts() {
    let f = first_fn(
        r#"
verified total def f(bits: Int64 where 0 <= bits <= 8) -> res: Int64 where 0 <= res <= 255
  bits * 2
end
"#,
    );
    assert_eq!(f.contracts.len(), 2);
    assert!(matches!(f.contracts[0].kind, ContractKind::Requires));
    assert!(matches!(f.contracts[1].kind, ContractKind::Ensures));
    // Also works on 1-line `= expr` functions
    let f2 = first_fn(
        "def g(x: Int64 where x >= 0) -> res: Int64 where res >= 0 = x + 1\n",
    );
    assert_eq!(f2.contracts.len(), 2);
}

#[test]
fn in_and_not_in_operators_and_forall_coexist() {
    let stmts = first_fn_stmts(
        r#"
def check(x: Int64, m: Int64) -> Bool
  a = x in 200..299
  b = m in (4, 6, 9, 11)
  c = x not in 200..299
  d = m !in (4, 6, 9, 11)
  a && b && c && d
end
"#,
    );
    assert!(matches!(
        &stmts[0].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::Binary { op: BinOp::In, .. },
                ..
            },
            ..
        }
    ));
    assert!(matches!(
        &stmts[1].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::Binary { op: BinOp::In, .. },
                ..
            },
            ..
        }
    ));
    assert!(matches!(
        &stmts[2].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::Unary {
                    op: UnaryOp::Not,
                    expr,
                },
                ..
            },
            ..
        } if matches!(&expr.kind, ExprKind::Binary { op: BinOp::In, .. })
    ));
    assert!(matches!(
        &stmts[3].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::Unary {
                    op: UnaryOp::Not,
                    expr,
                },
                ..
            },
            ..
        } if matches!(&expr.kind, ExprKind::Binary { op: BinOp::In, .. })
    ));
}

#[test]
fn coalesce_assign_or_do_block_and_parallel_swap() {
    let stmts = first_fn_stmts(
        r#"
def sugar(a: Int64, b: Int64)
  @cache ??= compute()
  port ??= 8080
  user = find(a) or do
log("missing")
return
  end
  a, b = b, a
  arr[i], arr[j] = arr[j], arr[i]
end
"#,
    );
    assert!(matches!(
        &stmts[0].kind,
        StmtKind::Assign {
            op: AssignOp::CoalesceAssign,
            ..
        }
    ));
    assert!(matches!(
        &stmts[1].kind,
        StmtKind::Assign {
            op: AssignOp::CoalesceAssign,
            ..
        }
    ));
    assert!(matches!(
        &stmts[2].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::OrControl {
                    fallback: OrFallback::Block(b),
                    ..
                },
                ..
            },
            ..
        } if b.len() == 2
    ));
    assert!(matches!(
        &stmts[3].kind,
        StmtKind::Assign {
            target: AssignTarget::Tuple(names),
            value: Expr { kind: ExprKind::Tuple(vs), .. },
            ..
        } if names == &["a", "b"] && vs.len() == 2
    ));
    assert!(matches!(
        &stmts[4].kind,
        StmtKind::Assign {
            target: AssignTarget::Multi(ts),
            value: Expr { kind: ExprKind::Tuple(vs), .. },
            ..
        } if ts.len() == 2 && vs.len() == 2
    ));
}

#[test]
fn struct_update_with_and_contextual_ident() {
    let stmts = first_fn_stmts(
        r#"
def upd(cfg: Config, tls: Bool) -> Config
  with = 42
  c1 = cfg with { port: 443, tls: }
  c2 = c1 with { host: "0.0.0.0" }
  c2
end
"#,
    );
    assert!(matches!(
        &stmts[0].kind,
        StmtKind::Assign {
            target: AssignTarget::Expr(Expr {
                kind: ExprKind::Ident(n),
                ..
            }),
            ..
        } if n == "with"
    ));
    match &stmts[1].kind {
        StmtKind::Assign { value, .. } => match &value.kind {
            ExprKind::StructUpdate { updates, .. } => {
                assert_eq!(updates.len(), 2);
                assert_eq!(updates[0].0, "port");
                assert_eq!(updates[1].0, "tls");
                assert!(matches!(&updates[1].1.kind, ExprKind::Ident(s) if s == "tls"));
            }
            other => panic!("expected StructUpdate, got {other:?}"),
        },
        other => panic!("expected Assign, got {other:?}"),
    }
}

#[test]
fn map_literals_disambiguated_from_blocks() {
    let stmts = first_fn_stmts(
        r#"
def maps(xs: Array[Int64])
  empty = {}
  m = { "k" => "v", "n" => "2" }
  b1 = xs.select { it > 0 }
  b2 = xs.map { |x| { "x" => x } }
  b3 = xs.map { { "x" => it } }
  puts { "a" => 1 }
end
"#,
    );
    assert!(matches!(
        &stmts[0].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::MapLit(e),
                ..
            },
            ..
        } if e.is_empty()
    ));
    assert!(matches!(
        &stmts[1].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::MapLit(e),
                ..
            },
            ..
        } if e.len() == 2
    ));
    assert!(matches!(
        &stmts[2].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::Call { block: Some(b), .. },
                ..
            },
            ..
        } if b.params == ["it"]
    ));
    assert!(matches!(
        &stmts[3].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::Call { block: Some(b), .. },
                ..
            },
            ..
        } if b.params == ["x"]
            && matches!(
                &b.body[0].kind,
                StmtKind::Expr(Expr { kind: ExprKind::MapLit(e), .. }) if e.len() == 1
            )
    ));
    assert!(matches!(
        &stmts[4].kind,
        StmtKind::Assign {
            value: Expr {
                kind: ExprKind::Call { block: Some(b), .. },
                ..
            },
            ..
        } if b.params == ["it"]
            && matches!(
                &b.body[0].kind,
                StmtKind::Expr(Expr { kind: ExprKind::MapLit(e), .. }) if e.len() == 1
            )
    ));
    assert!(matches!(
        &stmts[5].kind,
        StmtKind::Expr(Expr {
            kind: ExprKind::Call { args, block: None, .. },
            ..
        }) if args.len() == 1 && matches!(&args[0].value.kind, ExprKind::MapLit(e) if e.len() == 1)
    ));
}
