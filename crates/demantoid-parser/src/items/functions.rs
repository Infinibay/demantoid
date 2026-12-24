use demantoid_ast::*;
use demantoid_lexer::TokenKind;

use crate::parser::Parser;

impl Parser {
    // ==================== Functions & Contracts ====================

    pub(crate) fn parse_fn(&mut self, allow_abstract: bool) -> Result<FnDecl, ()> {
        self.parse_fn_with_attrs(allow_abstract, Vec::new())
    }

    pub(crate) fn parse_fn_with_attrs(
        &mut self,
        allow_abstract: bool,
        attrs: Vec<Attribute>,
    ) -> Result<FnDecl, ()> {
        let start = attrs
            .first()
            .map(|a| a.span)
            .unwrap_or_else(|| self.peek().span);
        let mut modifiers = FnModifiers::default();

        loop {
            match self.peek_kind() {
                TokenKind::KwPub => {
                    self.bump();
                    modifiers.is_pub = true;
                }
                TokenKind::Ident(s) if s == "verified" => {
                    self.bump();
                    modifiers.is_verified = true;
                }
                TokenKind::Ident(s) if s == "total" => {
                    self.bump();
                    modifiers.is_total = true;
                }
                TokenKind::Ident(s) if s == "pure" => {
                    self.bump();
                    modifiers.is_pure = true;
                }
                TokenKind::Ident(s) if s == "spec" => {
                    self.bump();
                    modifiers.is_spec = true;
                }
                TokenKind::Ident(s) if s == "view" => {
                    self.bump();
                    modifiers.is_view = true;
                }
                TokenKind::Ident(s) if s == "gpu" => {
                    self.bump();
                    modifiers.is_gpu = true;
                }
                TokenKind::Ident(s) if s == "kernel" => {
                    self.bump();
                    modifiers.is_gpu = true;
                    modifiers.is_gpu_kernel = true;
                }
                TokenKind::Ident(s) if s == "trusted" => {
                    self.bump();
                    let reason = self.parse_opt_trusted_reason()?;
                    modifiers.trusted_reason = Some(reason);
                    self.skip_only_newlines();
                }
                _ => break,
            }
        }

        self.expect(TokenKind::KwDef, "`def`")?;
        let (name, _) = self.expect_ident_like("function name")?;
        let generics = self.parse_opt_generic_params()?;

        let mut params = Vec::new();
        let mut inline_contracts = Vec::new();
        if matches!(self.peek_kind(), TokenKind::LParen) {
            self.bump();
            self.skip_only_newlines();
            while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                params.push(self.parse_param(&mut inline_contracts)?);
                self.skip_only_newlines();
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    self.skip_only_newlines();
                } else {
                    break;
                }
            }
            self.expect(TokenKind::RParen, "`)`")?;
        }

        let ret = if matches!(self.peek_kind(), TokenKind::Arrow) {
            self.bump();
            let spec = if matches!(self.peek_kind(), TokenKind::Ident(_))
                && matches!(self.peek_at(1).kind, TokenKind::Colon)
            {
                let (binding, _) = self.expect_ident("return binding")?;
                self.bump(); // `:`
                let ty = self.parse_type()?;
                ReturnSpec {
                    binding: Some(binding),
                    ty,
                }
            } else {
                let ty = self.parse_type()?;
                ReturnSpec { binding: None, ty }
            };
            if matches!(self.peek_kind(), TokenKind::KwWhere) {
                let wstart = self.bump().span;
                let expr = self.parse_expr()?;
                let cspan = wstart.merge(expr.span);
                inline_contracts.push(ContractClause {
                    kind: ContractKind::Ensures,
                    expr,
                    span: cspan,
                });
            }
            Some(spec)
        } else {
            None
        };

        let extern_alias = if self.at_ident("as")
            && matches!(self.peek_at(1).kind, TokenKind::StringLit(_))
        {
            self.bump(); // `as`
            if let TokenKind::StringLit(s) = self.bump().kind {
                Some(s)
            } else {
                None
            }
        } else {
            None
        };

        // 1-line body `= expr`
        if matches!(self.peek_kind(), TokenKind::Eq) {
            self.bump();
            self.skip_only_newlines();
            let expr = self.parse_expr()?;
            let span = start.merge(expr.span);
            return Ok(FnDecl {
                attrs,
                modifiers,
                name,
                generics,
                params,
                ret,
                extern_alias,
                contracts: inline_contracts,
                body: Some(FnBody::Expr(expr)),
                span,
            });
        }

        self.skip_newlines();

        // Inside `trait` or `extern_spec`: abstract signature without `end` if next token starts
        // another member (optionally preceded by `#[...]`) or closes the enclosing block.
        if allow_abstract
            && !self.at_contract_clause()
            && (matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof)
                || self.looks_like_attributed_fn_start())
        {
            let end = self.tokens[self.pos.saturating_sub(1)].span;
            return Ok(FnDecl {
                attrs,
                modifiers,
                name,
                generics,
                params,
                ret,
                extern_alias,
                contracts: inline_contracts,
                body: None,
                span: start.merge(end),
            });
        }

        let mut contracts = inline_contracts;
        contracts.extend(self.parse_contract_clauses()?);

        if allow_abstract && matches!(self.peek_kind(), TokenKind::KwEnd) {
            // Only consume `end` as the method's own terminator when the following non-newline
            // token is another member (`def`/`#[cfg]`) or the enclosing `trait`/`extern_spec`'s `end`.
            let mut look = self.pos + 1;
            while look < self.tokens.len()
                && matches!(self.tokens[look].kind, TokenKind::Newline | TokenKind::Semi)
            {
                look += 1;
            }
            let next_continues_block = match self.tokens.get(look).map(|t| &t.kind) {
                Some(TokenKind::KwEnd | TokenKind::KwDef | TokenKind::KwPub | TokenKind::HashBracket) => true,
                Some(TokenKind::Ident(s))
                    if matches!(s.as_str(), "verified" | "total" | "trusted" | "spec") =>
                {
                    true
                }
                _ => false,
            };
            let end = if next_continues_block {
                self.bump().span
            } else {
                self.tokens[self.pos.saturating_sub(1)].span
            };
            return Ok(FnDecl {
                attrs,
                modifiers,
                name,
                generics,
                params,
                ret,
                extern_alias,
                contracts,
                body: None,
                span: start.merge(end),
            });
        }

        if allow_abstract && (self.looks_like_attributed_fn_start() || self.at_eof()) {
            let end = self.tokens[self.pos.saturating_sub(1)].span;
            return Ok(FnDecl {
                attrs,
                modifiers,
                name,
                generics,
                params,
                ret,
                extern_alias,
                contracts,
                body: None,
                span: start.merge(end),
            });
        }

        let stmts = self.parse_block_until_end()?;
        let end = self.expect(TokenKind::KwEnd, "`end` for function")?.span;

        Ok(FnDecl {
            attrs,
            modifiers,
            name,
            generics,
            params,
            ret,
            extern_alias,
            contracts,
            body: Some(FnBody::Block(stmts)),
            span: start.merge(end),
        })
    }

    pub(crate) fn parse_opt_trusted_reason(&mut self) -> Result<String, ()> {
        let mut reason = String::new();
        if matches!(self.peek_kind(), TokenKind::LParen) {
            self.bump();
            self.skip_only_newlines();
            while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                if matches!(self.peek_kind(), TokenKind::Ident(_))
                    && matches!(self.peek_at(1).kind, TokenKind::Colon)
                {
                    let (k, _) = self.expect_ident("named arg")?;
                    self.bump(); // `:`
                    if let TokenKind::StringLit(s) = self.peek_kind().clone() {
                        self.bump();
                        if k == "reason" {
                            reason = s;
                        } else {
                            self.error(
                                format!("unknown `trusted(...)` argument `{k}`; expected `reason:`"),
                                self.tokens[self.pos.saturating_sub(1)].span,
                            );
                        }
                    } else {
                        let bad_span = self.peek().span;
                        let _ = self.parse_expr()?;
                        self.error("expected string literal for `trusted(reason: ...)`", bad_span);
                    }
                } else if let TokenKind::StringLit(s) = self.peek_kind().clone() {
                    self.bump();
                    reason = s;
                } else {
                    let bad_span = self.peek().span;
                    let _ = self.parse_expr()?;
                    self.error("expected string literal or `reason: \"...\"` in `trusted(...)`", bad_span);
                }
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    self.skip_only_newlines();
                } else {
                    break;
                }
            }
            self.expect(TokenKind::RParen, "`)`")?;
        }
        Ok(reason)
    }

    pub(crate) fn parse_param(&mut self, inline_contracts: &mut Vec<ContractClause>) -> Result<Param, ()> {
        let start = self.peek().span;
        if self.at_ident("uses") && matches!(self.peek_at(1).kind, TokenKind::LParen) {
            self.bump(); // `uses`
            self.bump(); // `(`
            let mut items = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                let istart = self.peek().span;
                let is_mut = if matches!(self.peek_kind(), TokenKind::KwMut) {
                    self.bump();
                    true
                } else {
                    false
                };
                let (field, fend) = self.expect_field_ref()?;
                items.push(UsesItem {
                    is_mut,
                    field,
                    span: istart.merge(fend),
                });
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            let end = self.expect(TokenKind::RParen, "`)`")?.span;
            return Ok(Param::Uses {
                items,
                span: start.merge(end),
            });
        }

        let mode = match self.peek_kind() {
            TokenKind::KwMut => {
                self.bump();
                ParamMode::Mut
            }
            TokenKind::KwTake => {
                self.bump();
                ParamMode::Take
            }
            TokenKind::Ident(s) if s == "using" => {
                self.bump();
                ParamMode::Using
            }
            _ => ParamMode::Borrow,
        };

        let (name, _) = self.expect_ident("parameter name")?;
        self.expect(TokenKind::Colon, "`:`")?;
        let ty = self.parse_type()?;
        let mut end = ty.span;
        let mut default = None;
        if matches!(self.peek_kind(), TokenKind::KwWhere) {
            let wstart = self.bump().span;
            let expr = self.parse_expr()?;
            end = expr.span;
            inline_contracts.push(ContractClause {
                kind: ContractKind::Requires,
                span: wstart.merge(expr.span),
                expr,
            });
        }
        if matches!(self.peek_kind(), TokenKind::Eq) {
            self.bump();
            self.skip_only_newlines();
            let expr = self.parse_expr()?;
            end = expr.span;
            default = Some(expr);
        }
        if matches!(self.peek_kind(), TokenKind::KwWhere) {
            let wstart = self.bump().span;
            let expr = self.parse_expr()?;
            end = expr.span;
            inline_contracts.push(ContractClause {
                kind: ContractKind::Requires,
                span: wstart.merge(expr.span),
                expr,
            });
        }
        let span = start.merge(end);
        Ok(Param::Regular {
            mode,
            name,
            ty,
            default,
            span,
        })
    }

    pub(crate) fn at_contract_clause(&self) -> bool {
        matches!(
            self.peek_kind(),
            TokenKind::Ident(s)
                if matches!(s.as_str(), "requires" | "ensures" | "invariant" | "decreases")
        )
    }

    pub(crate) fn parse_contract_clauses(&mut self) -> Result<Vec<ContractClause>, ()> {
        let mut clauses = Vec::new();
        while self.at_contract_clause() {
            let tok = self.bump();
            let kind = match &tok.kind {
                TokenKind::Ident(s) if s == "requires" => ContractKind::Requires,
                TokenKind::Ident(s) if s == "ensures" => ContractKind::Ensures,
                TokenKind::Ident(s) if s == "invariant" => ContractKind::Invariant,
                _ => ContractKind::Decreases,
            };
            let expr = self.parse_expr()?;
            let span = tok.span.merge(expr.span);
            clauses.push(ContractClause { kind, expr, span });
            self.skip_newlines();
        }
        Ok(clauses)
    }
}
