use demantoid_ast::*;
use demantoid_lexer::TokenKind;

use crate::parser::Parser;

impl Parser {
    // ==================== Generics & Types ====================

    pub(crate) fn parse_opt_generic_params(&mut self) -> Result<Vec<GenericParam>, ()> {
        if matches!(self.peek_kind(), TokenKind::Lt) {
            let span = self.peek().span;
            self.errors.push(
                Diagnostic::new(
                    "Demantoid uses square brackets `[T]` for generics, not angle brackets `<T>`",
                    span,
                )
                .with_code("P0016")
                .with_label("replace `<...>` with `[...]`")
                .with_help("write generic parameters with brackets, e.g. `struct Box[T]` or `def id[T](x: T) -> T`"),
            );
            return Err(());
        }
        if !matches!(self.peek_kind(), TokenKind::LBracket) {
            return Ok(Vec::new());
        }
        self.bump();
        let mut params = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
            let start = self.peek().span;
            if matches!(self.peek_kind(), TokenKind::KwConst) {
                self.bump();
                let (name, _) = self.expect_ident("const generic name")?;
                self.expect(TokenKind::Colon, "`:`")?;
                let ty = self.parse_type()?;
                let span = start.merge(ty.span);
                params.push(GenericParam::Const { name, ty, span });
            } else {
                let (name, nspan) = self.expect_ident("generic parameter name")?;
                let mut bounds = Vec::new();
                if matches!(self.peek_kind(), TokenKind::Colon) {
                    self.bump();
                    bounds.push(self.parse_type_bound()?);
                    while matches!(self.peek_kind(), TokenKind::Plus) {
                        self.bump();
                        bounds.push(self.parse_type_bound()?);
                    }
                }
                let span = bounds
                    .last()
                    .map(|b| nspan.merge(b.span))
                    .unwrap_or(nspan);
                params.push(GenericParam::Type { name, bounds, span });
            }
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RBracket, "`]`")?;
        Ok(params)
    }

    pub(crate) fn parse_type_bound(&mut self) -> Result<TypeExpr, ()> {
        let start = self.peek().span;
        if self.at_ident("any") {
            self.bump();
            let inner = self.parse_type_bound()?;
            let span = start.merge(inner.span);
            return Ok(TypeExpr {
                kind: TypeKind::Any(Box::new(inner)),
                span,
            });
        }
        if matches!(self.peek_kind(), TokenKind::KwMut) {
            self.bump();
            let inner = self.parse_type_bound()?;
            let span = start.merge(inner.span);
            return Ok(TypeExpr {
                kind: TypeKind::Mut(Box::new(inner)),
                span,
            });
        }
        self.parse_type_atom()
    }

    pub(crate) fn parse_type(&mut self) -> Result<TypeExpr, ()> {
        if !self.enter_depth() {
            return Err(());
        }
        let res = self.parse_type_inner();
        self.depth -= 1;
        res
    }

    pub(crate) fn parse_type_inner(&mut self) -> Result<TypeExpr, ()> {
        let start = self.peek().span;
        if self.at_ident("any") {
            self.bump();
            let inner = self.parse_type()?;
            let span = start.merge(inner.span);
            return Ok(TypeExpr {
                kind: TypeKind::Any(Box::new(inner)),
                span,
            });
        }
        if matches!(self.peek_kind(), TokenKind::KwMut) {
            self.bump();
            let inner = self.parse_type()?;
            let span = start.merge(inner.span);
            return Ok(TypeExpr {
                kind: TypeKind::Mut(Box::new(inner)),
                span,
            });
        }

        let first = self.parse_type_atom()?;
        if matches!(self.peek_kind(), TokenKind::Plus) {
            let mut items = vec![first];
            while matches!(self.peek_kind(), TokenKind::Plus) {
                self.bump();
                items.push(self.parse_type_atom()?);
            }
            let span = items.first().unwrap().span.merge(items.last().unwrap().span);
            return Ok(TypeExpr {
                kind: TypeKind::Sum(items),
                span,
            });
        }
        Ok(first)
    }

    pub(crate) fn parse_type_atom(&mut self) -> Result<TypeExpr, ()> {
        let start = self.peek().span;
        let is_indirect = self.at_ident("indirect")
            && !matches!(
                self.peek_at(1).kind,
                TokenKind::Colon
                    | TokenKind::Comma
                    | TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::Newline
                    | TokenKind::Eof
            );
        if is_indirect {
            self.bump();
        }
        let mut ty = if matches!(self.peek_kind(), TokenKind::LParen) {
            self.bump();
            let mut elems = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                elems.push(self.parse_type()?);
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            let end = self.expect(TokenKind::RParen, "`)`")?.span;
            if matches!(self.peek_kind(), TokenKind::Arrow) {
                self.bump();
                let ret = self.parse_type()?;
                let fspan = start.merge(ret.span);
                TypeExpr {
                    kind: TypeKind::Fn {
                        params: elems,
                        ret: Box::new(ret),
                    },
                    span: fspan,
                }
            } else {
                TypeExpr {
                    kind: TypeKind::Tuple(elems),
                    span: start.merge(end),
                }
            }
        } else {
            let (first, mut end) = self.expect_ident("type name")?;
            if matches!(first.as_str(), "Fn" | "FnPtr")
                && matches!(self.peek_kind(), TokenKind::LParen)
            {
                self.bump(); // `(`
                let mut params = Vec::new();
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    params.push(self.parse_type()?);
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                end = self.expect(TokenKind::RParen, "`)` in `Fn(...)` type")?.span;
                let ret = if matches!(self.peek_kind(), TokenKind::Arrow) {
                    self.bump();
                    let r = self.parse_type()?;
                    end = r.span;
                    r
                } else {
                    TypeExpr {
                        kind: TypeKind::Named {
                            path: vec!["Unit".to_string()],
                            args: Vec::new(),
                        },
                        span: end,
                    }
                };
                TypeExpr {
                    kind: TypeKind::Fn {
                        params,
                        ret: Box::new(ret),
                    },
                    span: start.merge(end),
                }
            } else {
                let mut path = vec![first];
                while matches!(self.peek_kind(), TokenKind::ColonColon | TokenKind::Dot) {
                    self.bump();
                    let (seg, sp) = self.expect_ident("type path segment")?;
                    path.push(seg);
                    end = sp;
                }
                let mut args = Vec::new();
                if matches!(self.peek_kind(), TokenKind::Lt) {
                    let span = self.peek().span;
                    self.errors.push(
                        Diagnostic::new(
                            "Demantoid uses square brackets `[T]` for generic type arguments, not `<T>`",
                            span,
                        )
                        .with_code("P0016")
                        .with_label("replace `<...>` with `[...]`")
                        .with_help("write generic types with brackets, e.g. `Array[Int64]` or `Option[String]`"),
                    );
                    return Err(());
                }
                if matches!(self.peek_kind(), TokenKind::LBracket) {
                    args = self.parse_type_args(&mut end)?;
                }
                TypeExpr {
                    kind: TypeKind::Named { path, args },
                    span: start.merge(end),
                }
            }
        };

        if is_indirect {
            let span = start.merge(ty.span);
            ty = TypeExpr {
                kind: TypeKind::Indirect(Box::new(ty)),
                span,
            };
        }

        while matches!(self.peek_kind(), TokenKind::Question) {
            let q = self.bump().span;
            let span = ty.span.merge(q);
            ty = TypeExpr {
                kind: TypeKind::Optional(Box::new(ty)),
                span,
            };
        }

        Ok(ty)
    }

    pub(crate) fn parse_type_args(&mut self, end_span: &mut Span) -> Result<Vec<TypeArg>, ()> {
        self.expect(TokenKind::LBracket, "`[`")?;
        let mut args = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
            args.push(self.parse_type_arg()?);
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        *end_span = self.expect(TokenKind::RBracket, "`]`")?.span;
        Ok(args)
    }

    pub(crate) fn is_const_ident_name(s: &str) -> bool {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    }

    pub(crate) fn lparen_starts_const_expr(&self) -> bool {
        if !matches!(self.peek_kind(), TokenKind::LParen) {
            return false;
        }
        // Scan balanced parens: tuple types `(A, B)` contain a top-level comma or non-const type names;
        // parenthesized const expressions like `(N + 1)` or `(2 * 4)` have no top-level comma and start with
        // an integer literal, unary `-`, nested `(`, or all-uppercase const identifier.
        let starts_like_const = match &self.peek_at(1).kind {
            TokenKind::IntLit(_) | TokenKind::Minus | TokenKind::LParen => true,
            TokenKind::Ident(s) => Self::is_const_ident_name(s),
            _ => false,
        };
        if !starts_like_const {
            return false;
        }
        let mut depth = 0usize;
        let mut k = 0usize;
        loop {
            match &self.peek_at(k).kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return true;
                    }
                }
                TokenKind::Comma if depth == 1 => return false,
                TokenKind::Eof => return false,
                _ => {}
            }
            k += 1;
        }
    }

    pub(crate) fn parse_type_arg(&mut self) -> Result<TypeArg, ()> {
        // Const expressions like `256`, `N + 1`, `(N + 1) * 2`, or `BLOCK_SIZE * CAPACITY`.
        // Disambiguate `(A, B)` tuple types and `Display + Eq` sum types from const expressions.
        let is_const_expr = matches!(
            self.peek_kind(),
            TokenKind::IntLit(_) | TokenKind::Colon | TokenKind::StringLit(_)
        )
            || self.lparen_starts_const_expr()
            || match (self.peek_kind(), &self.peek_at(1).kind) {
                (
                    TokenKind::Ident(_),
                    TokenKind::Star
                    | TokenKind::Minus
                    | TokenKind::Slash
                    | TokenKind::Percent
                    | TokenKind::Shl
                    | TokenKind::Shr,
                ) => true,
                (TokenKind::Ident(lhs), TokenKind::Plus) if Self::is_const_ident_name(lhs) => {
                    match &self.peek_at(2).kind {
                        TokenKind::IntLit(_) | TokenKind::LParen | TokenKind::Minus => true,
                        TokenKind::Ident(rhs) => Self::is_const_ident_name(rhs),
                        _ => false,
                    }
                }
                (TokenKind::Ident(_), TokenKind::ColonColon) => {
                    matches!(&self.peek_at(2).kind, TokenKind::Ident(rhs) if Self::is_const_ident_name(rhs))
                }
                _ => false,
            };
        if is_const_expr {
            Ok(TypeArg::ConstExpr(self.parse_expr()?))
        } else {
            Ok(TypeArg::Type(self.parse_type()?))
        }
    }
}
