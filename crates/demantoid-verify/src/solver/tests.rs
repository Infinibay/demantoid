use super::*;
use crate::vir::ObligationKind;
use demantoid_ast::Span;

fn empty_module() -> VirModule {
    VirModule {
        name: "Test".to_string(),
        functions: HashMap::new(),
        obligations: Vec::new(),
        spec_profiles: Vec::new(),
        fn_source_files: HashMap::new(),
    }
}

fn make_ob(
    params: Vec<(&str, VirType)>,
    assumptions: Vec<VirExpr>,
    goal: VirExpr,
) -> VirObligation {
    VirObligation {
        name: "test_ob".to_string(),
        fn_name: "test_fn".to_string(),
        kind: ObligationKind::Ensures,
        span: Span::new(0, 0),
        params: params.into_iter().map(|(n, t)| (n.to_string(), t)).collect(),
        assumptions,
        goal,
    }
}

#[test]
fn soundness_bitwise_and_shr_do_not_collide_with_simplex_slacks() {
    // Regression test: previously, multi-var constraints allocated slack IDs >= N in LiaSolver,
    // and then BitAnd (x & 255) / Shr (x >> 1) interned div_mod q/r at IDs N, N+1, colliding
    // with those slacks and falsely proving `y == 0`!
    let m = empty_module();

    // Case 1: BitAnd mask alongside multi-var linear constraints
    let false_ob_and = make_ob(
        vec![("x", VirType::Int), ("y", VirType::Int), ("z", VirType::Int)],
        vec![
            VirExpr::ge(VirExpr::Var("x".into()), VirExpr::int(0)),
            VirExpr::ge(VirExpr::Var("y".into()), VirExpr::int(0)),
            VirExpr::le(
                VirExpr::add(VirExpr::Var("x".into()), VirExpr::Var("y".into())),
                VirExpr::int(10),
            ),
            VirExpr::eq(
                VirExpr::Var("z".into()),
                VirExpr::BitAnd(Box::new(VirExpr::Var("x".into())), Box::new(VirExpr::int(255))),
            ),
        ],
        VirExpr::eq(VirExpr::Var("y".into()), VirExpr::int(0)),
    );
    assert!(
        matches!(prove_obligation(&m, &false_ob_and), ProofResult::Failed { .. }),
        "must NOT prove false theorem y == 0 when x + y <= 10 and z == (x & 255)"
    );

    // Case 2: Shr alongside multi-var linear constraints
    let false_ob_shr = make_ob(
        vec![("x", VirType::Int), ("y", VirType::Int), ("z", VirType::Int)],
        vec![
            VirExpr::ge(VirExpr::Var("x".into()), VirExpr::int(0)),
            VirExpr::ge(VirExpr::Var("y".into()), VirExpr::int(0)),
            VirExpr::le(
                VirExpr::add(VirExpr::Var("x".into()), VirExpr::Var("y".into())),
                VirExpr::int(10),
            ),
            VirExpr::eq(
                VirExpr::Var("z".into()),
                VirExpr::Shr(Box::new(VirExpr::Var("x".into())), Box::new(VirExpr::int(1))),
            ),
        ],
        VirExpr::eq(VirExpr::Var("y".into()), VirExpr::int(0)),
    );
    assert!(
        matches!(prove_obligation(&m, &false_ob_shr), ProofResult::Failed { .. }),
        "must NOT prove false theorem y == 0 when x + y <= 10 and z == (x >> 1)"
    );

    // Valid theorem with same setup MUST still be proved
    let valid_ob = make_ob(
        vec![("x", VirType::Int), ("y", VirType::Int), ("z", VirType::Int)],
        vec![
            VirExpr::ge(VirExpr::Var("x".into()), VirExpr::int(0)),
            VirExpr::ge(VirExpr::Var("y".into()), VirExpr::int(0)),
            VirExpr::le(
                VirExpr::add(VirExpr::Var("x".into()), VirExpr::Var("y".into())),
                VirExpr::int(10),
            ),
            VirExpr::eq(
                VirExpr::Var("z".into()),
                VirExpr::BitAnd(Box::new(VirExpr::Var("x".into())), Box::new(VirExpr::int(255))),
            ),
        ],
        VirExpr::eq(
            VirExpr::Var("z".into()),
            VirExpr::tmod(VirExpr::Var("x".into()), VirExpr::int(256)),
        ),
    );
    assert!(matches!(
        prove_obligation(&m, &valid_ob),
        ProofResult::Proved { .. }
    ));
}

#[test]
fn soundness_fncall_summary_not_hoisted_out_of_untaken_branch_or_let() {
    // helper(a): requires a > 0, ensures res >= 1 && res <= a (no pure_body -> uses summary)
    let mut m = empty_module();
    m.functions.insert(
        "helper".to_string(),
        VirFnSummary {
            name: "helper".to_string(),
            params: vec![("a".to_string(), VirType::Int)],
            ret_binding: "res".to_string(),
            ret_ty: VirType::Int,
            has_mut_params: false,
            param_refinements: Vec::new(),
            requires: vec![VirExpr::gt(VirExpr::Var("a".into()), VirExpr::int(0))],
            ensures: vec![VirExpr::and(
                VirExpr::ge(VirExpr::Var("res".into()), VirExpr::int(1)),
                VirExpr::le(VirExpr::Var("res".into()), VirExpr::Var("a".into())),
            )],
            pure_body: None,
        },
    );

    // False theorem: `let r = if a > 0 then helper(a) else 0; r >= 1`
    // (When a <= 0, r == 0; hoisting `1 <= helper(a) <= a` unconditionally made a <= 0 UNSAT!)
    let call_a = VirExpr::FnCall {
        name: "helper".to_string(),
        args: vec![VirExpr::Var("a".into())],
    };
    let ite_expr = VirExpr::ite(
        VirExpr::gt(VirExpr::Var("a".into()), VirExpr::int(0)),
        call_a.clone(),
        VirExpr::int(0),
    );
    let false_ob = make_ob(
        vec![("a", VirType::Int)],
        vec![],
        VirExpr::ge(ite_expr.clone(), VirExpr::int(1)),
    );
    assert!(
        matches!(prove_obligation(&m, &false_ob), ProofResult::Failed { .. }),
        "must NOT prove false postcondition on untaken else branch"
    );

    // False theorem: dead branch `if false then helper(a) else 0` must NOT force `a > 0`
    let dead_branch_ob = make_ob(
        vec![("a", VirType::Int)],
        vec![VirExpr::eq(
            VirExpr::ite(VirExpr::Bool(false), call_a.clone(), VirExpr::int(0)),
            VirExpr::int(0),
        )],
        VirExpr::gt(VirExpr::Var("a".into()), VirExpr::int(0)),
    );
    assert!(
        matches!(prove_obligation(&m, &dead_branch_ob), ProofResult::Failed { .. }),
        "must NOT hoist summary from dead if-false branch"
    );

    // Valid theorem: `if a > 0 then helper(a) else 0` is always >= 0
    let valid_ob = make_ob(
        vec![("a", VirType::Int)],
        vec![],
        VirExpr::ge(ite_expr, VirExpr::int(0)),
    );
    assert!(matches!(
        prove_obligation(&m, &valid_ob),
        ProofResult::Proved { .. }
    ));

    // Scoped Let with shadowing: outer `a < 0`, inner `let a = y + 1; helper(a) >= 1` where `y >= 0`.
    // Must NOT confuse inner `a` with outer `a` (which would falsely prove `false`),
    // AND must prove `helper(a) >= 1`!
    let let_false_ob = make_ob(
        vec![("a", VirType::Int), ("y", VirType::Int)],
        vec![
            VirExpr::lt(VirExpr::Var("a".into()), VirExpr::int(0)),
            VirExpr::ge(VirExpr::Var("y".into()), VirExpr::int(0)),
        ],
        VirExpr::Let {
            name: "a".to_string(),
            val: Box::new(VirExpr::add(VirExpr::Var("y".into()), VirExpr::int(1))),
            body: Box::new(VirExpr::eq(call_a.clone(), VirExpr::int(999))),
        },
    );
    assert!(
        matches!(prove_obligation(&m, &let_false_ob), ProofResult::Failed { .. }),
        "must NOT falsely prove helper(a) == 999 under shadowed let"
    );

    let let_valid_ob = make_ob(
        vec![("a", VirType::Int), ("y", VirType::Int)],
        vec![
            VirExpr::lt(VirExpr::Var("a".into()), VirExpr::int(0)),
            VirExpr::ge(VirExpr::Var("y".into()), VirExpr::int(0)),
        ],
        VirExpr::Let {
            name: "a".to_string(),
            val: Box::new(VirExpr::add(VirExpr::Var("y".into()), VirExpr::int(1))),
            body: Box::new(VirExpr::ge(call_a, VirExpr::int(1))),
        },
    );
    assert!(matches!(
        prove_obligation(&m, &let_valid_ob),
        ProofResult::Proved { .. }
    ));
}

#[test]
fn soundness_ite_splitting_respects_let_scope() {
    let m = empty_module();
    // Outer `x < 0`, `a == 5`, `!flag`.
    // Assumption: `flag || (let x = a + 1; res == (if x > 0 then 1 else 2))`
    // Inner `x = 6 > 0`, so `res == 1` (NOT `res == 2`).
    let inner_let = VirExpr::Let {
        name: "x".to_string(),
        val: Box::new(VirExpr::add(VirExpr::Var("a".into()), VirExpr::int(1))),
        body: Box::new(VirExpr::eq(
            VirExpr::Var("res".into()),
            VirExpr::ite(
                VirExpr::gt(VirExpr::Var("x".into()), VirExpr::int(0)),
                VirExpr::int(1),
                VirExpr::int(2),
            ),
        )),
    };
    let base_assumptions = vec![
        VirExpr::lt(VirExpr::Var("x".into()), VirExpr::int(0)),
        VirExpr::eq(VirExpr::Var("a".into()), VirExpr::int(5)),
        VirExpr::not(VirExpr::Var("flag".into())),
        VirExpr::or(VirExpr::Var("flag".into()), inner_let),
    ];

    let false_ob = make_ob(
        vec![
            ("x", VirType::Int),
            ("a", VirType::Int),
            ("res", VirType::Int),
            ("flag", VirType::Bool),
        ],
        base_assumptions.clone(),
        VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(2)),
    );
    assert!(
        matches!(prove_obligation(&m, &false_ob), ProofResult::Failed { .. }),
        "must NOT escape Let scope during Ite splitting and prove res == 2"
    );

    let valid_ob = make_ob(
        vec![
            ("x", VirType::Int),
            ("a", VirType::Int),
            ("res", VirType::Int),
            ("flag", VirType::Bool),
        ],
        base_assumptions,
        VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(1)),
    );
    assert!(matches!(
        prove_obligation(&m, &valid_ob),
        ProofResult::Proved { .. }
    ));

    // Also test `Let` directly inside an `Ite` condition with shadowing outer `x < 0`
    let ite_cond_let = VirExpr::ite(
        VirExpr::Let {
            name: "x".to_string(),
            val: Box::new(VirExpr::add(VirExpr::Var("a".into()), VirExpr::int(1))),
            body: Box::new(VirExpr::gt(VirExpr::Var("x".into()), VirExpr::int(0))),
        },
        VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(1)),
        VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(2)),
    );
    let cond_assumptions = vec![
        VirExpr::lt(VirExpr::Var("x".into()), VirExpr::int(0)),
        VirExpr::eq(VirExpr::Var("a".into()), VirExpr::int(5)),
        ite_cond_let,
    ];
    let cond_false_ob = make_ob(
        vec![("x", VirType::Int), ("a", VirType::Int), ("res", VirType::Int)],
        cond_assumptions.clone(),
        VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(2)),
    );
    assert!(
        matches!(prove_obligation(&m, &cond_false_ob), ProofResult::Failed { .. }),
        "must NOT escape Let inside Ite condition and prove res == 2"
    );
    let cond_valid_ob = make_ob(
        vec![("x", VirType::Int), ("a", VirType::Int), ("res", VirType::Int)],
        cond_assumptions,
        VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(1)),
    );
    assert!(matches!(
        prove_obligation(&m, &cond_valid_ob),
        ProofResult::Proved { .. }
    ));
}

#[test]
fn bool_shadowing_and_uninterpreted_predicate_contradiction() {
    let m = empty_module();
    // Bool param `b` shadowed by `let b = x + 1; b == x + 1` (int, not bool!)
    let ob = make_ob(
        vec![("b", VirType::Bool), ("x", VirType::Int)],
        vec![VirExpr::Var("b".into())],
        VirExpr::Let {
            name: "b".to_string(),
            val: Box::new(VirExpr::add(VirExpr::Var("x".into()), VirExpr::int(1))),
            body: Box::new(VirExpr::eq(
                VirExpr::Var("b".into()),
                VirExpr::add(VirExpr::Var("x".into()), VirExpr::int(1)),
            )),
        },
    );
    assert!(matches!(
        prove_obligation(&m, &ob),
        ProofResult::Proved { .. }
    ));

    // Uninterpreted boolean predicate `p(x)` assumed true proves `p(x)`
    let pred = VirExpr::FnCall {
        name: "p".to_string(),
        args: vec![VirExpr::Var("x".into())],
    };
    let pred_ob = make_ob(vec![("x", VirType::Int)], vec![pred.clone()], pred);
    assert!(matches!(
        prove_obligation(&m, &pred_ob),
        ProofResult::Proved { .. }
    ));
}

#[test]
fn soundness_capture_avoiding_substitution_in_let_and_unfold() {
    let mut m = empty_module();
    // `let a = x; (let x = 1; a == 1)` with `x == 5` must be FALSE (outer x is 5, not 1)!
    let cap_expr = VirExpr::Let {
        name: "a".to_string(),
        val: Box::new(VirExpr::Var("x".into())),
        body: Box::new(VirExpr::Let {
            name: "x".to_string(),
            val: Box::new(VirExpr::int(1)),
            body: Box::new(VirExpr::eq(VirExpr::Var("a".into()), VirExpr::int(1))),
        }),
    };
    let false_ob = make_ob(
        vec![("x", VirType::Int)],
        vec![VirExpr::eq(VirExpr::Var("x".into()), VirExpr::int(5))],
        cap_expr,
    );
    assert!(
        matches!(prove_obligation(&m, &false_ob), ProofResult::Failed { .. }),
        "variable capture must NOT prove 5 == 1"
    );

    // Unfolding `helper(a, b) = (let x = a + 1; x + b)` with `helper(10, x)` and `x == 5`:
    // Result is 11 + 5 = 16, NOT 11 + 11 = 22!
    m.functions.insert(
        "helper".to_string(),
        VirFnSummary {
            name: "helper".to_string(),
            params: vec![
                ("a".to_string(), VirType::Int),
                ("b".to_string(), VirType::Int),
            ],
            ret_binding: "res".to_string(),
            ret_ty: VirType::Int,
            has_mut_params: false,
            param_refinements: Vec::new(),
            requires: Vec::new(),
            ensures: Vec::new(),
            pure_body: Some(VirExpr::Let {
                name: "x".to_string(),
                val: Box::new(VirExpr::add(VirExpr::Var("a".into()), VirExpr::int(1))),
                body: Box::new(VirExpr::add(VirExpr::Var("x".into()), VirExpr::Var("b".into()))),
            }),
        },
    );
    let call = VirExpr::FnCall {
        name: "helper".to_string(),
        args: vec![VirExpr::int(10), VirExpr::Var("x".into())],
    };
    let false_unfold = make_ob(
        vec![("x", VirType::Int)],
        vec![VirExpr::eq(VirExpr::Var("x".into()), VirExpr::int(5))],
        VirExpr::eq(call.clone(), VirExpr::int(22)),
    );
    assert!(
        matches!(prove_obligation(&m, &false_unfold), ProofResult::Failed { .. }),
        "unfolding must NOT capture caller variable x"
    );
    let valid_unfold = make_ob(
        vec![("x", VirType::Int)],
        vec![VirExpr::eq(VirExpr::Var("x".into()), VirExpr::int(5))],
        VirExpr::eq(call, VirExpr::int(16)),
    );
    assert!(matches!(
        prove_obligation(&m, &valid_unfold),
        ProofResult::Proved { .. }
    ));
}

#[test]
fn soundness_opaque_pure_body_and_contract_do_not_equate_distinct_calls() {
    let mut m = empty_module();
    // Function whose pure_body contains an Opaque node
    m.functions.insert(
        "lookup".to_string(),
        VirFnSummary {
            name: "lookup".to_string(),
            params: vec![("i".to_string(), VirType::Int)],
            ret_binding: "res".to_string(),
            ret_ty: VirType::Int,
            has_mut_params: false,
            param_refinements: Vec::new(),
            requires: Vec::new(),
            ensures: vec![VirExpr::eq(
                VirExpr::Var("res".into()),
                VirExpr::Opaque("arr_elem_0".into()),
            )],
            pure_body: Some(VirExpr::Opaque("arr_elem_0".into())),
        },
    );

    let c1 = VirExpr::FnCall {
        name: "lookup".to_string(),
        args: vec![VirExpr::int(1)],
    };
    let c2 = VirExpr::FnCall {
        name: "lookup".to_string(),
        args: vec![VirExpr::int(2)],
    };

    let false_eq = make_ob(vec![], vec![], VirExpr::eq(c1.clone(), c2));
    assert!(
        matches!(prove_obligation(&m, &false_eq), ProofResult::Failed { .. }),
        "must NOT prove lookup(1) == lookup(2) for opaque function"
    );

    let valid_refl = make_ob(vec![], vec![], VirExpr::eq(c1.clone(), c1));
    assert!(matches!(
        prove_obligation(&m, &valid_refl),
        ProofResult::Proved { .. }
    ));
}

#[test]
fn soundness_shl_constant_folding_checks_i64_overflow() {
    let m = empty_module();
    // `1 << 63` wraps to i64::MIN (< 0) in signed 64-bit arithmetic; must NOT prove > 0!
    let false_shl_63 = make_ob(
        vec![],
        vec![],
        VirExpr::gt(
            VirExpr::Shl(Box::new(VirExpr::int(1)), Box::new(VirExpr::int(63))),
            VirExpr::int(0),
        ),
    );
    assert!(
        matches!(prove_obligation(&m, &false_shl_63), ProofResult::Failed { .. }),
        "must NOT fold 1 << 63 as positive 2^63"
    );

    // `2 << 63` overflows even u64; must NOT prove > 0!
    let false_shl_u64 = make_ob(
        vec![],
        vec![],
        VirExpr::gt(
            VirExpr::Shl(Box::new(VirExpr::int(2)), Box::new(VirExpr::int(63))),
            VirExpr::int(0),
        ),
    );
    assert!(
        matches!(prove_obligation(&m, &false_shl_u64), ProofResult::Failed { .. }),
        "must NOT fold 2 << 63 as positive 2^64"
    );

    // Safe shifts within i64::MAX must still fold and prove
    let valid_shl = make_ob(
        vec![],
        vec![],
        VirExpr::and(
            VirExpr::eq(
                VirExpr::Shl(Box::new(VirExpr::int(3)), Box::new(VirExpr::int(2))),
                VirExpr::int(12),
            ),
            VirExpr::eq(
                VirExpr::Shl(Box::new(VirExpr::int(5)), Box::new(VirExpr::int(0))),
                VirExpr::int(5),
            ),
        ),
    );
    assert!(matches!(
        prove_obligation(&m, &valid_shl),
        ProofResult::Proved { .. }
    ));
}

#[test]
fn soundness_adt_constructors_tags_and_payloads() {
    let m = empty_module();

    // Negative: Some(v) == None MUST fail
    let some_eq_none = make_ob(
        vec![("v", VirType::Int)],
        vec![],
        VirExpr::eq(
            VirExpr::ctor("Some", vec![VirExpr::Var("v".into())]),
            VirExpr::ctor("None", vec![]),
        ),
    );
    assert!(matches!(
        prove_obligation(&m, &some_eq_none),
        ProofResult::Failed { .. }
    ));

    // Positive: Some(v) != None MUST prove
    let some_ne_none = make_ob(
        vec![("v", VirType::Int)],
        vec![],
        VirExpr::ne(
            VirExpr::ctor("Some", vec![VirExpr::Var("v".into())]),
            VirExpr::ctor("None", vec![]),
        ),
    );
    assert!(matches!(
        prove_obligation(&m, &some_ne_none),
        ProofResult::Proved { .. }
    ));

    // Symbolic Option: r == Some(5) ==> is_Some(r) && arg_Some_0(r) == 5
    let sym_ok = make_ob(
        vec![("r", VirType::Int)],
        vec![VirExpr::eq(
            VirExpr::Var("r".into()),
            VirExpr::ctor("Some", vec![VirExpr::int(5)]),
        )],
        VirExpr::and(
            VirExpr::is_variant(VirExpr::Var("r".into()), "Some"),
            VirExpr::eq(
                VirExpr::ctor_arg(VirExpr::Var("r".into()), "Some", 0),
                VirExpr::int(5),
            ),
        ),
    );
    assert!(matches!(
        prove_obligation(&m, &sym_ok),
        ProofResult::Proved { .. }
    ));

    // Negative: symbolic Option r == Some(5) MUST NOT prove arg == 6 or is_None(r)
    let sym_bad_arg = make_ob(
        vec![("r", VirType::Int)],
        vec![VirExpr::eq(
            VirExpr::Var("r".into()),
            VirExpr::ctor("Some", vec![VirExpr::int(5)]),
        )],
        VirExpr::eq(
            VirExpr::ctor_arg(VirExpr::Var("r".into()), "Some", 0),
            VirExpr::int(6),
        ),
    );
    assert!(matches!(
        prove_obligation(&m, &sym_bad_arg),
        ProofResult::Failed { .. }
    ));

    let sym_bad_tag = make_ob(
        vec![("r", VirType::Int)],
        vec![VirExpr::eq(
            VirExpr::Var("r".into()),
            VirExpr::ctor("Some", vec![VirExpr::int(5)]),
        )],
        VirExpr::is_variant(VirExpr::Var("r".into()), "None"),
    );
    assert!(matches!(
        prove_obligation(&m, &sym_bad_tag),
        ProofResult::Failed { .. }
    ));
}

#[test]
fn soundness_array_row_and_congruence() {
    let m = empty_module();
    let a = VirExpr::Var("a".into());
    let i = VirExpr::Var("i".into());
    let j = VirExpr::Var("j".into());
    let v = VirExpr::Var("v".into());

    // Positive ROW same-index: select(store(a, i, v), i) == v
    let row_same = make_ob(
        vec![("i", VirType::Int), ("v", VirType::Int)],
        vec![],
        VirExpr::eq(
            VirExpr::select(VirExpr::store(a.clone(), i.clone(), v.clone()), i.clone()),
            v.clone(),
        ),
    );
    assert!(matches!(
        prove_obligation(&m, &row_same),
        ProofResult::Proved { .. }
    ));

    // Positive ROW distinct-index: i != j ==> select(store(a, i, v), j) == select(a, j)
    let row_diff_ok = make_ob(
        vec![("i", VirType::Int), ("j", VirType::Int), ("v", VirType::Int)],
        vec![VirExpr::ne(i.clone(), j.clone())],
        VirExpr::eq(
            VirExpr::select(VirExpr::store(a.clone(), i.clone(), v.clone()), j.clone()),
            VirExpr::select(a.clone(), j.clone()),
        ),
    );
    assert!(matches!(
        prove_obligation(&m, &row_diff_ok),
        ProofResult::Proved { .. }
    ));

    // Negative ROW without i != j: select(store(a, i, v), j) == select(a, j) MUST FAIL
    let row_diff_bad = make_ob(
        vec![("i", VirType::Int), ("j", VirType::Int), ("v", VirType::Int)],
        vec![],
        VirExpr::eq(
            VirExpr::select(VirExpr::store(a.clone(), i.clone(), v.clone()), j.clone()),
            VirExpr::select(a.clone(), j.clone()),
        ),
    );
    assert!(matches!(
        prove_obligation(&m, &row_diff_bad),
        ProofResult::Failed { .. }
    ));

    // Positive congruence: i == j ==> select(a, i) == select(a, j)
    let cong_ok = make_ob(
        vec![("i", VirType::Int), ("j", VirType::Int)],
        vec![VirExpr::eq(i.clone(), j.clone())],
        VirExpr::eq(VirExpr::select(a.clone(), i.clone()), VirExpr::select(a.clone(), j.clone())),
    );
    assert!(matches!(
        prove_obligation(&m, &cong_ok),
        ProofResult::Proved { .. }
    ));

    // Negative congruence: without i == j, select(a, i) == select(a, j) MUST FAIL
    let cong_bad = make_ob(
        vec![("i", VirType::Int), ("j", VirType::Int)],
        vec![],
        VirExpr::eq(VirExpr::select(a.clone(), i), VirExpr::select(a, j)),
    );
    assert!(matches!(
        prove_obligation(&m, &cong_bad),
        ProofResult::Failed { .. }
    ));
}

#[test]
fn soundness_forall_range_and_count_bool_axioms() {
    let m = empty_module();
    let a = VirExpr::Var("a".into());
    let i = VirExpr::Var("i".into());
    let j = VirExpr::Var("j".into());
    let cap = VirExpr::Var("cap".into());

    // Positive: step extension `(forall k in 0..i: a[k]) && a[i] && 0 <= i ==> forall k in 0..(i+1): a[k]`
    let fa_i = VirExpr::ForallRange {
        var: "k".into(),
        lo: Box::new(VirExpr::int(0)),
        hi: Box::new(i.clone()),
        body: Box::new(VirExpr::select(a.clone(), VirExpr::Var("k".into()))),
    };
    let fa_i1 = VirExpr::ForallRange {
        var: "k".into(),
        lo: Box::new(VirExpr::int(0)),
        hi: Box::new(VirExpr::add(i.clone(), VirExpr::int(1))),
        body: Box::new(VirExpr::select(a.clone(), VirExpr::Var("k".into()))),
    };
    let step_ok = make_ob(
        vec![("i", VirType::Int)],
        vec![
            VirExpr::le(VirExpr::int(0), i.clone()),
            fa_i.clone(),
            VirExpr::select(a.clone(), i.clone()),
        ],
        fa_i1.clone(),
    );
    assert!(matches!(
        prove_obligation(&m, &step_ok),
        ProofResult::Proved { .. }
    ));

    // Negative: step extension WITHOUT a[i] MUST FAIL
    let step_bad = make_ob(
        vec![("i", VirType::Int)],
        vec![VirExpr::le(VirExpr::int(0), i.clone()), fa_i.clone()],
        fa_i1,
    );
    assert!(matches!(
        prove_obligation(&m, &step_bad),
        ProofResult::Failed { .. }
    ));

    // Negative: storing false at j < i violates forall k in 0..i: store(a, j, false)[k]
    let fa_stored = VirExpr::ForallRange {
        var: "k".into(),
        lo: Box::new(VirExpr::int(0)),
        hi: Box::new(i.clone()),
        body: Box::new(VirExpr::select(
            VirExpr::store(a.clone(), j.clone(), VirExpr::Bool(false)),
            VirExpr::Var("k".into()),
        )),
    };
    let store_violates = make_ob(
        vec![("i", VirType::Int), ("j", VirType::Int)],
        vec![
            VirExpr::le(VirExpr::int(0), j.clone()),
            VirExpr::lt(j.clone(), i.clone()),
            fa_i,
        ],
        fa_stored,
    );
    assert!(matches!(
        prove_obligation(&m, &store_violates),
        ProofResult::Failed { .. }
    ));

    // Negative: count_bool with out-of-bounds idx MUST NOT apply store-update decrement
    let count_oob_bad = make_ob(
        vec![("i", VirType::Int), ("cap", VirType::Int)],
        vec![
            VirExpr::gt(cap.clone(), VirExpr::int(0)),
            VirExpr::not(VirExpr::select(a.clone(), i.clone())),
        ],
        VirExpr::eq(
            VirExpr::CountBool {
                array: Box::new(VirExpr::store(a.clone(), i, VirExpr::Bool(true))),
                len: Box::new(cap.clone()),
                target: false,
            },
            VirExpr::sub(
                VirExpr::CountBool {
                    array: Box::new(a),
                    len: Box::new(cap),
                    target: false,
                },
                VirExpr::int(1),
            ),
        ),
    );
    assert!(matches!(
        prove_obligation(&m, &count_oob_bad),
        ProofResult::Failed { .. }
    ));

    // Negative (Bug #7): `forall k in 0..cap: select(select(cells, k), k)` (diagonal only)
    // MUST NOT match `count_bool(select(cells, k), cap, false) == 0` via variable capture!
    let cells = VirExpr::Var("cells".into());
    let k_free = VirExpr::Var("k".into());
    let cap2 = VirExpr::Var("cap".into());
    let diag_fa = VirExpr::ForallRange {
        var: "k".into(),
        lo: Box::new(VirExpr::int(0)),
        hi: Box::new(cap2.clone()),
        body: Box::new(VirExpr::select(
            VirExpr::select(cells.clone(), VirExpr::Var("k".into())),
            VirExpr::Var("k".into()),
        )),
    };
    let diag_bad = make_ob(
        vec![("k", VirType::Int), ("cap", VirType::Int)],
        vec![
            VirExpr::gt(cap2.clone(), VirExpr::int(1)),
            VirExpr::le(VirExpr::int(0), k_free.clone()),
            VirExpr::lt(k_free.clone(), cap2.clone()),
            diag_fa,
        ],
        VirExpr::eq(
            VirExpr::CountBool {
                array: Box::new(VirExpr::select(cells, k_free)),
                len: Box::new(cap2),
                target: false,
            },
            VirExpr::int(0),
        ),
    );
    assert!(matches!(
        prove_obligation(&m, &diag_bad),
        ProofResult::Failed { .. }
    ));
}
