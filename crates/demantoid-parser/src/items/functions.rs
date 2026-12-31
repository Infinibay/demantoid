use demantoid_ast::*;
use demantoid_lexer::TokenKind;

use crate::parser::Parser;

impl Parser {
    // ==================== Functions & Contracts ====================

    pub(crate) fn parse_fn(&mut self, allow_abstract: bool) -> Result<FnDecl, ()> {
        self.parse_fn_with_attrs(allow_abstract, Vec::new())
    }

    pub(crate) fn parse_fn_dm_sym(&mut self) -> Result<FnDecl, ()> {
        self.parse_fn_inner(false, true, Vec::new())
    }

    pub(crate) fn parse_fn_with_attrs(
        &mut self,
        allow_abstract: bool,
        attrs: Vec<Attribute>,
    ) -> Result<FnDecl, ()> {
        let is_dm_sym = attrs.iter().any(|a| a.name == "dm_sym");
        self.parse_fn_inner(allow_abstract, is_dm_sym, attrs)
    }

    fn parse_fn_inner(
        &mut self,
        allow_abstract: bool,
        allow_dm_sym_bodyless: bool,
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
                TokenKind::Ident(s) if s == "safe" => {
                    self.bump();
                    modifiers.is_safe = true;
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
                TokenKind::Ident(s) if s == "async" => {
                    self.bump();
                    modifiers.is_async = true;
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
            let ffi_ownership = self.parse_opt_ffi_return_ownership()?;
            let spec = if matches!(self.peek_kind(), TokenKind::Ident(_))
                && matches!(self.peek_at(1).kind, TokenKind::Colon)
            {
                let (binding, _) = self.expect_ident("return binding")?;
                self.bump(); // `:`
                let ty = self.parse_type()?;
                ReturnSpec {
                    binding: Some(binding),
                    ffi_ownership,
                    ty,
                }
            } else {
                let ty = self.parse_type()?;
                ReturnSpec {
                    binding: None,
                    ffi_ownership,
                    ty,
                }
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
                    if matches!(s.as_str(), "verified" | "total" | "trusted" | "spec" | "safe") =>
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

        if allow_dm_sym_bodyless && matches!(self.peek_kind(), TokenKind::KwEnd) {
            let end = self.bump().span;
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
                            let span = self.tokens[self.pos.saturating_sub(1)].span;
                            self.errors.push(
                                Diagnostic::new(
                                    format!("unknown `trusted(...)` argument `{k}`; expected `reason:`"),
                                    span,
                                )
                                .with_code("P0011")
                                .with_label("expected `reason: \"...\"`")
                                .with_help("example: `trusted(reason: \"pointer verified non-null\") do ... end`"),
                            );
                        }
                    } else {
                        let bad_span = self.peek().span;
                        let _ = self.parse_expr()?;
                        self.errors.push(
                            Diagnostic::new("expected string literal for `trusted(reason: ...)`", bad_span)
                                .with_code("P0011")
                                .with_label("expected a quoted string explaining why this block is safe")
                                .with_help("example: `trusted(reason: \"bounds checked before FFI call\")`"),
                        );
                    }
                } else if let TokenKind::StringLit(s) = self.peek_kind().clone() {
                    self.bump();
                    reason = s;
                } else {
                    let bad_span = self.peek().span;
                    let _ = self.parse_expr()?;
                    self.errors.push(
                        Diagnostic::new(
                            "expected string literal or `reason: \"...\"` in `trusted(...)`",
                            bad_span,
                        )
                        .with_code("P0011")
                        .with_label("expected `reason: \"...\"`")
                        .with_help("example: `trusted(reason: \"why this FFI call is safe\") do ... end`"),
                    );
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

        let ffi_ownership = self.parse_opt_ffi_param_ownership()?;
        let explicit_mode = match self.peek_kind() {
            TokenKind::KwMut => {
                self.bump();
                Some(ParamMode::Mut)
            }
            TokenKind::KwTake => {
                self.bump();
                Some(ParamMode::Take)
            }
            TokenKind::Ident(s) if s == "using" => {
                self.bump();
                Some(ParamMode::Using)
            }
            _ => None,
        };
        let mode = match (explicit_mode, &ffi_ownership) {
            (Some(m), _) => m,
            (None, Some(FfiParamOwnership::OutOwned { .. } | FfiParamOwnership::OutStatic)) => ParamMode::Mut,
            (None, Some(FfiParamOwnership::Consumes { .. })) => ParamMode::Take,
            (None, _) => ParamMode::Borrow,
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
            ffi_ownership,
            name,
            ty,
            default,
            span,
        })
    }

    pub(crate) fn parse_opt_ffi_param_ownership(&mut self) -> Result<Option<FfiParamOwnership>, ()> {
        let next_is_colon = matches!(self.peek_at(1).kind, TokenKind::Colon);
        if next_is_colon {
            return Ok(None);
        }
        match self.peek_kind() {
            TokenKind::Ident(s) if s == "borrows" => {
                self.bump();
                Ok(Some(FfiParamOwnership::Borrows))
            }
            TokenKind::Ident(s) if s == "borrows_mut" => {
                self.bump();
                Ok(Some(FfiParamOwnership::BorrowsMut))
            }
            TokenKind::Ident(s) if s == "out_static" => {
                self.bump();
                Ok(Some(FfiParamOwnership::OutStatic))
            }
            TokenKind::Ident(s) if s == "consumes" => {
                self.bump();
                let mut allocator = None;
                if matches!(self.peek_kind(), TokenKind::LParen) {
                    self.bump();
                    self.skip_only_newlines();
                    while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                        if self.at_ident("allocator") {
                            self.bump();
                            self.expect(TokenKind::Colon, "`:` after `allocator`")?;
                            allocator = Some(self.parse_extern_allocator()?);
                        } else if matches!(self.peek_kind(), TokenKind::Colon) {
                            allocator = Some(self.parse_extern_allocator()?);
                        } else {
                            let bad = self.peek().span;
                            self.errors.push(
                                Diagnostic::new(
                                    "expected `allocator: :libc | :dme | :custom(...)` in `consumes(...)`",
                                    bad,
                                )
                                .with_code("P0012")
                                .with_label("invalid `consumes(...)` option")
                                .with_help("example: `consumes(allocator: :libc) p: RawPtr`"),
                            );
                            return Err(());
                        }
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.bump();
                            self.skip_only_newlines();
                        } else {
                            break;
                        }
                    }
                    self.expect(TokenKind::RParen, "`)` after `consumes(...)`")?;
                }
                Ok(Some(FfiParamOwnership::Consumes { allocator }))
            }
            TokenKind::Ident(s) if s == "out_owned" => {
                self.bump();
                let mut non_null = false;
                let mut on_cond = None;
                let mut nullable = false;
                let mut destructor = None;
                if matches!(self.peek_kind(), TokenKind::LParen) {
                    self.bump();
                    self.skip_only_newlines();
                    while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                        if self.at_ident("non_null") && !matches!(self.peek_at(1).kind, TokenKind::Colon) {
                            self.bump();
                            non_null = true;
                        } else if self.at_ident("on") && matches!(self.peek_at(1).kind, TokenKind::Colon) {
                            self.bump();
                            self.bump();
                            let expr = self.parse_expr()?;
                            on_cond = Some(format!("{expr:?}"));
                        } else if self.at_ident("nullable") && matches!(self.peek_at(1).kind, TokenKind::Colon) {
                            self.bump();
                            self.bump();
                            match self.peek_kind() {
                                TokenKind::KwTrue => { self.bump(); nullable = true; }
                                TokenKind::KwFalse => { self.bump(); nullable = false; }
                                _ => {
                                    let span = self.peek().span;
                                    self.errors.push(
                                        Diagnostic::new("expected `true` or `false` after `nullable:`", span)
                                            .with_code("P0012")
                                            .with_label("expected boolean literal")
                                            .with_help("write `nullable: true` or `nullable: false`"),
                                    );
                                    return Err(());
                                }
                            }
                        } else if self.at_ident("destructor") && matches!(self.peek_at(1).kind, TokenKind::Colon) {
                            self.bump();
                            self.bump();
                            if let TokenKind::StringLit(s) = self.peek_kind().clone() {
                                self.bump();
                                destructor = Some(s);
                            } else {
                                let span = self.peek().span;
                                self.errors.push(
                                    Diagnostic::new("expected string literal after `destructor:`", span)
                                        .with_code("P0012")
                                        .with_label("expected quoted C destructor symbol")
                                        .with_help("example: `destructor: \"sqlite3_close_v2\"`"),
                                );
                                return Err(());
                            }
                        } else {
                            let span = self.peek().span;
                            self.errors.push(
                                Diagnostic::new(
                                    "unknown option in `out_owned(...)`; expected `non_null`, `on:`, `nullable:`, or `destructor:`",
                                    span,
                                )
                                .with_code("P0012")
                                .with_label("unknown `out_owned(...)` option")
                                .with_help("example: `out_owned(non_null, destructor: \"sqlite3_close_v2\") mut db: RawPtr`"),
                            );
                            return Err(());
                        }
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.bump();
                            self.skip_only_newlines();
                        } else {
                            break;
                        }
                    }
                    self.expect(TokenKind::RParen, "`)` after `out_owned(...)`")?;
                }
                Ok(Some(FfiParamOwnership::OutOwned {
                    non_null,
                    on_cond,
                    nullable,
                    destructor,
                }))
            }
            _ => Ok(None),
        }
    }

    pub(crate) fn parse_opt_ffi_return_ownership(&mut self) -> Result<Option<FfiReturnOwnership>, ()> {
        match self.peek_kind() {
            TokenKind::Ident(s) if s == "borrows_static" && !matches!(self.peek_at(1).kind, TokenKind::Colon) => {
                self.bump();
                Ok(Some(FfiReturnOwnership::BorrowsStatic))
            }
            TokenKind::Ident(s) if s == "borrows_from" && matches!(self.peek_at(1).kind, TokenKind::LParen) => {
                self.bump();
                self.bump(); // `(`
                let (param, _) = self.expect_ident("borrowed parameter name")?;
                self.expect(TokenKind::RParen, "`)` after `borrows_from(...)`")?;
                Ok(Some(FfiReturnOwnership::BorrowsFrom { param }))
            }
            TokenKind::Ident(s) if s == "returns_owned" && !matches!(self.peek_at(1).kind, TokenKind::Colon) => {
                self.bump();
                let mut allocator = None;
                let mut destructor = None;
                let mut nullable = false;
                if matches!(self.peek_kind(), TokenKind::LParen) {
                    self.bump();
                    self.skip_only_newlines();
                    while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                        if self.at_ident("allocator") && matches!(self.peek_at(1).kind, TokenKind::Colon) {
                            self.bump();
                            self.bump();
                            allocator = Some(self.parse_extern_allocator()?);
                        } else if self.at_ident("destructor") && matches!(self.peek_at(1).kind, TokenKind::Colon) {
                            self.bump();
                            self.bump();
                            if let TokenKind::StringLit(s) = self.peek_kind().clone() {
                                self.bump();
                                destructor = Some(s);
                            } else {
                                let span = self.peek().span;
                                self.errors.push(
                                    Diagnostic::new("expected string literal after `destructor:`", span)
                                        .with_code("P0012")
                                        .with_label("expected quoted C destructor symbol")
                                        .with_help("example: `destructor: \"X509_free\"`"),
                                );
                                return Err(());
                            }
                        } else if self.at_ident("nullable") && matches!(self.peek_at(1).kind, TokenKind::Colon) {
                            self.bump();
                            self.bump();
                            match self.peek_kind() {
                                TokenKind::KwTrue => { self.bump(); nullable = true; }
                                TokenKind::KwFalse => { self.bump(); nullable = false; }
                                _ => {
                                    let span = self.peek().span;
                                    self.errors.push(
                                        Diagnostic::new("expected `true` or `false` after `nullable:`", span)
                                            .with_code("P0012")
                                            .with_label("expected boolean literal")
                                            .with_help("write `nullable: true` or `nullable: false`"),
                                    );
                                    return Err(());
                                }
                            }
                        } else {
                            let span = self.peek().span;
                            self.errors.push(
                                Diagnostic::new(
                                    "unknown option in `returns_owned(...)`; expected `allocator:`, `destructor:`, or `nullable:`",
                                    span,
                                )
                                .with_code("P0012")
                                .with_label("unknown `returns_owned(...)` option")
                                .with_help("example: `returns_owned(allocator: :libc, nullable: true)`"),
                            );
                            return Err(());
                        }
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.bump();
                            self.skip_only_newlines();
                        } else {
                            break;
                        }
                    }
                    self.expect(TokenKind::RParen, "`)` after `returns_owned(...)`")?;
                }
                Ok(Some(FfiReturnOwnership::ReturnsOwned {
                    allocator,
                    destructor,
                    nullable,
                }))
            }
            _ => Ok(None),
        }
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
