use demantoid_ast::*;
use demantoid_lexer::{Token, TokenKind};

use crate::parser::Parser;

impl Parser {
    pub(crate) fn parse_when_pattern(&mut self) -> Result<Pattern, ()> {
        let first = self.parse_pattern()?;
        if matches!(self.peek_kind(), TokenKind::Comma) {
            let mut pats = vec![first];
            while matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                self.skip_only_newlines();
                pats.push(self.parse_pattern()?);
            }
            Ok(Pattern::Or(pats))
        } else {
            Ok(first)
        }
    }

    pub(crate) fn parse_pattern_bound_expr(&mut self) -> Result<Expr, ()> {
        if matches!(self.peek_kind(), TokenKind::Minus) {
            let start = self.bump().span;
            let inner = self.parse_pattern_bound_expr()?;
            let span = start.merge(inner.span);
            return Ok(Expr {
                kind: ExprKind::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(inner),
                },
                span,
            });
        }
        let mut expr = self.parse_primary()?;
        loop {
            if matches!(self.peek_kind(), TokenKind::ColonColon) {
                self.bump();
                let (member, mspan) = self.expect_ident_like("path member")?;
                let span = expr.span.merge(mspan);
                expr = Expr {
                    kind: ExprKind::Path {
                        base: Box::new(expr),
                        member,
                    },
                    span,
                };
            } else if matches!(self.peek_kind(), TokenKind::Dot) {
                self.bump();
                let (field, fspan) = self.expect_ident_like("constant or field name")?;
                let span = expr.span.merge(fspan);
                expr = Expr {
                    kind: ExprKind::FieldAccess {
                        base: Box::new(expr),
                        field,
                        safe_nav: false,
                    },
                    span,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    pub(crate) fn parse_pattern(&mut self) -> Result<Pattern, ()> {
        if !self.enter_depth() {
            return Err(());
        }
        let res = self.parse_pattern_inner();
        self.depth -= 1;
        res
    }

    pub(crate) fn parse_pattern_inner(&mut self) -> Result<Pattern, ()> {
        match self.peek().clone() {
            Token {
                kind: TokenKind::Ident(s),
                ..
            } if s == "_" => {
                self.bump();
                Ok(Pattern::Wildcard)
            }
            Token {
                kind: TokenKind::Ident(first),
                span: first_span,
            } => {
                self.bump();
                let mut path = vec![first.clone()];
                let mut expr = Expr {
                    kind: ExprKind::Ident(first),
                    span: first_span,
                };
                if matches!(self.peek_kind(), TokenKind::Dot) {
                    while matches!(self.peek_kind(), TokenKind::Dot) {
                        self.bump();
                        let (field, fspan) = self.expect_ident_like("constant or field name")?;
                        path.push(field.clone());
                        let span = expr.span.merge(fspan);
                        expr = Expr {
                            kind: ExprKind::FieldAccess {
                                base: Box::new(expr),
                                field,
                                safe_nav: false,
                            },
                            span,
                        };
                    }
                    if !matches!(self.peek_kind(), TokenKind::ColonColon) {
                        if matches!(
                            self.peek_kind(),
                            TokenKind::DotDot | TokenKind::DotDotEq | TokenKind::DotDotDot
                        ) {
                            let op_kind = self.bump().kind;
                            let inclusive =
                                matches!(op_kind, TokenKind::DotDot | TokenKind::DotDotEq);
                            let end = self.parse_pattern_bound_expr()?;
                            return Ok(Pattern::Range {
                                start: Box::new(expr),
                                end: Box::new(end),
                                inclusive,
                            });
                        }
                        return Ok(Pattern::Literal(expr));
                    }
                }
                while matches!(self.peek_kind(), TokenKind::ColonColon) {
                    self.bump();
                    let (seg, seg_span) = self.expect_ident("pattern segment")?;
                    path.push(seg.clone());
                    let span = expr.span.merge(seg_span);
                    expr = Expr {
                        kind: ExprKind::Path {
                            base: Box::new(expr),
                            member: seg,
                        },
                        span,
                    };
                }
                if matches!(self.peek_kind(), TokenKind::LParen) {
                    self.bump();
                    let mut args = Vec::new();
                    while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                        args.push(self.parse_pattern()?);
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    self.expect(TokenKind::RParen, "`)`")?;
                    Ok(Pattern::Variant { path, args })
                } else if matches!(
                    self.peek_kind(),
                    TokenKind::DotDot | TokenKind::DotDotEq | TokenKind::DotDotDot
                ) {
                    let op_kind = self.bump().kind;
                    let inclusive = matches!(op_kind, TokenKind::DotDot | TokenKind::DotDotEq);
                    let end = self.parse_pattern_bound_expr()?;
                    Ok(Pattern::Range {
                        start: Box::new(expr),
                        end: Box::new(end),
                        inclusive,
                    })
                } else if path.len() > 1
                    || path[0]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_uppercase())
                {
                    Ok(Pattern::Variant {
                        path,
                        args: Vec::new(),
                    })
                } else {
                    Ok(Pattern::Ident(path.into_iter().next().unwrap()))
                }
            }
            Token {
                kind: TokenKind::LParen,
                ..
            } => {
                self.bump();
                let mut elems = Vec::new();
                let mut saw_comma = false;
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    elems.push(self.parse_pattern()?);
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        saw_comma = true;
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect(TokenKind::RParen, "`)`")?;
                if !saw_comma && elems.len() == 1 {
                    Ok(elems.into_iter().next().unwrap())
                } else {
                    Ok(Pattern::Tuple(elems))
                }
            }
            _ => {
                let start_expr = self.parse_pattern_bound_expr()?;
                if matches!(
                    self.peek_kind(),
                    TokenKind::DotDot | TokenKind::DotDotEq | TokenKind::DotDotDot
                ) {
                    let op_kind = self.bump().kind;
                    let inclusive = matches!(op_kind, TokenKind::DotDot | TokenKind::DotDotEq);
                    let end_expr = self.parse_pattern_bound_expr()?;
                    Ok(Pattern::Range {
                        start: Box::new(start_expr),
                        end: Box::new(end_expr),
                        inclusive,
                    })
                } else {
                    Ok(Pattern::Literal(start_expr))
                }
            }
        }
    }
}
