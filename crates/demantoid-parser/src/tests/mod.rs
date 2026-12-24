mod regressions;
mod syntax;

use std::path::PathBuf;

use demantoid_ast::*;

use crate::parse_str;

pub(super) fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples")
}


pub(super) fn first_fn(src: &str) -> FnDecl {
    let prog = parse_str(src).unwrap_or_else(|errs| {
        let rendered: Vec<_> = errs.iter().map(|e| e.render("test.dm", src)).collect();
        panic!("parse failed:\n{}", rendered.join("\n\n"));
    });
    prog.items
        .into_iter()
        .find_map(|it| match it.kind {
            ItemKind::Fn(f) => Some(f),
            _ => None,
        })
        .expect("expected a function item")
}

pub(super) fn first_fn_stmts(src: &str) -> Vec<Stmt> {
    match first_fn(src).body.expect("expected fn body") {
        FnBody::Block(stmts) => stmts,
        FnBody::Expr(e) => vec![Stmt {
            attrs: Vec::new(),
            span: e.span,
            kind: StmtKind::Expr(e),
        }],
    }
}
