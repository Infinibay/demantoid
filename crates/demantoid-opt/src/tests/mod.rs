use super::*;
use demantoid_ast::*;

pub(super) fn find_fn<'a>(prog: &'a Program, name: &str) -> Option<&'a FnDecl> {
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

pub(super) fn fn_body_stmts(f: &FnDecl) -> &[Stmt] {
    match f.body.as_ref().expect("fn body") {
        FnBody::Block(s) => s,
        FnBody::Expr(_) => panic!("expected block body"),
    }
}

pub(super) fn assert_no_negative_int_lit_in_expr(expr: &Expr) {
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

pub(super) fn assert_no_negative_int_lit_in_stmt(stmt: &Stmt) {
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

mod analysis;
mod passes;
mod soundness;
