use demantoid_ast::*;
use demantoid_lexer::TokenKind;

use crate::implicit_it::block_references_unbound_it;
use crate::parser::Parser;

impl Parser {
    pub(crate) fn parse_postfix(&mut self) -> Result<Expr, ()> {
        let expr = self.parse_primary()?;
        if matches!(
            self.peek_kind(),
            TokenKind::Dot
                | TokenKind::AmpDot
                | TokenKind::QuestionDot
                | TokenKind::Hash
                | TokenKind::ColonColon
                | TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::KwDo
                | TokenKind::LBrace
                | TokenKind::Ident(_)
        ) {
            self.parse_postfix_tail(expr)
        } else {
            Ok(expr)
        }
    }

    pub(crate) fn parse_postfix_tail(&mut self, mut expr: Expr) -> Result<Expr, ()> {
        loop {
            match self.peek_kind() {
                TokenKind::Dot | TokenKind::AmpDot | TokenKind::QuestionDot => {
                    let safe_nav = !matches!(self.peek_kind(), TokenKind::Dot);
                    self.bump();
                    let (field, fspan) = self.expect_ident_like("field or method name")?;
                    let span = expr.span.merge(fspan);
                    expr = Expr {
                        kind: ExprKind::FieldAccess {
                            base: Box::new(expr),
                            field,
                            safe_nav,
                        },
                        span,
                    };
                }
                TokenKind::Hash => {
                    self.bump();
                    let (method, mspan) = self.expect_ident_like("instance method name after `#`")?;
                    let span = expr.span.merge(mspan);
                    expr = Expr {
                        kind: ExprKind::MethodRef {
                            receiver: Box::new(expr),
                            method,
                        },
                        span,
                    };
                }
                TokenKind::ColonColon => {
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
                }
                TokenKind::LParen => {
                    let (args, sym_block, end) = self.parse_call_args()?;
                    let trailing_block = self.parse_opt_trailing_block()?;
                    if let (Some(_), Some(tb)) = (&sym_block, &trailing_block) {
                        self.errors.push(
                            Diagnostic::new(
                                "cannot pass both `&:method` and a trailing block",
                                tb.span,
                            )
                            .with_code("P0015")
                            .with_label("conflicting trailing block")
                            .with_help("keep either `&:method` or the `do ... end` / `{ ... }` block, not both"),
                        );
                    }
                    let block = trailing_block.or(sym_block);
                    let span_end = block.as_ref().map(|b| b.span).unwrap_or(end);
                    let span = expr.span.merge(span_end);
                    if let ExprKind::Call {
                        callee,
                        type_args,
                        args: existing_args,
                        block: existing_block,
                    } = expr.kind
                    {
                        if !type_args.is_empty()
                            && existing_args.is_empty()
                            && existing_block.is_none()
                        {
                            expr = Expr {
                                kind: ExprKind::Call {
                                    callee,
                                    type_args,
                                    args,
                                    block,
                                },
                                span,
                            };
                            continue;
                        }
                        expr = Expr {
                            kind: ExprKind::Call {
                                callee: Box::new(Expr {
                                    kind: ExprKind::Call {
                                        callee,
                                        type_args,
                                        args: existing_args,
                                        block: existing_block,
                                    },
                                    span: expr.span,
                                }),
                                type_args: Vec::new(),
                                args,
                                block,
                            },
                            span,
                        };
                    } else {
                        expr = Expr {
                            kind: ExprKind::Call {
                                callee: Box::new(expr),
                                type_args: Vec::new(),
                                args,
                                block,
                            },
                            span,
                        };
                    }
                }
                TokenKind::LBracket => {
                    // Uppercase identifier like `Array[UInt8]` / `Box[Int64]` -> type args,
                    // module-qualified `Mod::Array[UInt8].new()` -> type args,
                    // or generic call like `identity[Int64](42)` / `mod.identity[Int64](42)`.
                    let is_type_inst = (matches!(
                        &expr.kind,
                        ExprKind::Ident(name) if name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    ) && (self.looks_like_type_inst_brackets() || self.looks_like_fn_type_args()))
                        || (matches!(
                            &expr.kind,
                            ExprKind::Path { member, .. } if member.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                        ) && self.looks_like_type_inst_brackets())
                        || (matches!(
                            &expr.kind,
                            ExprKind::FieldAccess { field, .. } if field.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                        ) && self.looks_like_type_inst_brackets())
                        || (matches!(
                            &expr.kind,
                            ExprKind::Ident(_) | ExprKind::FieldAccess { .. } | ExprKind::Path { .. }
                        ) && self.looks_like_fn_type_args());
                    if is_type_inst {
                        let mut end = expr.span;
                        let type_args = self.parse_type_args(&mut end)?;
                        let span = expr.span.merge(end);
                        expr = Expr {
                            kind: ExprKind::Call {
                                callee: Box::new(expr),
                                type_args,
                                args: Vec::new(),
                                block: None,
                            },
                            span,
                        };
                    } else {
                        self.bump();
                        let index = self.parse_expr()?;
                        let end = self.expect(TokenKind::RBracket, "`]`")?.span;
                        let span = expr.span.merge(end);
                        expr = Expr {
                            kind: ExprKind::Index {
                                base: Box::new(expr),
                                index: Box::new(index),
                            },
                            span,
                        };
                    }
                }
                TokenKind::KwDo if !self.forbid_trailing_block => {
                    let block = self.parse_trailing_block()?;
                    let span = expr.span.merge(block.span);
                    expr = match expr.kind {
                        ExprKind::Call {
                            callee,
                            type_args,
                            args,
                            block: None,
                        } if !type_args.is_empty() && args.is_empty() => Expr {
                            kind: ExprKind::Call {
                                callee,
                                type_args,
                                args,
                                block: Some(block),
                            },
                            span,
                        },
                        kind => Expr {
                            kind: ExprKind::Call {
                                callee: Box::new(Expr {
                                    kind,
                                    span: expr.span,
                                }),
                                type_args: Vec::new(),
                                args: Vec::new(),
                                block: Some(block),
                            },
                            span,
                        },
                    };
                }
                TokenKind::LBrace if !self.looks_like_map_literal() => {
                    let block = self.parse_trailing_block()?;
                    let span = expr.span.merge(block.span);
                    expr = match expr.kind {
                        ExprKind::Call {
                            callee,
                            type_args,
                            args,
                            block: None,
                        } if !type_args.is_empty() && args.is_empty() => Expr {
                            kind: ExprKind::Call {
                                callee,
                                type_args,
                                args,
                                block: Some(block),
                            },
                            span,
                        },
                        kind => Expr {
                            kind: ExprKind::Call {
                                callee: Box::new(Expr {
                                    kind,
                                    span: expr.span,
                                }),
                                type_args: Vec::new(),
                                args: Vec::new(),
                                block: Some(block),
                            },
                            span,
                        },
                    };
                }
                TokenKind::Ident(s)
                    if s == "with"
                        && matches!(self.peek_at(1).kind, TokenKind::LBrace)
                        && !matches!(
                            &expr.kind,
                            ExprKind::Ident(n)
                                if matches!(n.as_str(), "puts" | "print" | "eputs" | "assert")
                        ) =>
                {
                    self.bump(); // `with`
                    self.bump(); // `{`
                    self.skip_only_newlines();
                    let mut updates = Vec::new();
                    while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                        let (fname, fspan) =
                            self.expect_ident_like("field name in `with` update")?;
                        self.expect(TokenKind::Colon, "`:` in `with` update")?;
                        self.skip_only_newlines();
                        let val = if matches!(self.peek_kind(), TokenKind::Comma | TokenKind::RBrace)
                        {
                            Expr {
                                kind: ExprKind::Ident(fname.clone()),
                                span: fspan,
                            }
                        } else {
                            self.parse_expr()?
                        };
                        updates.push((fname, val));
                        self.skip_only_newlines();
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.bump();
                            self.skip_only_newlines();
                        } else {
                            break;
                        }
                    }
                    let end = self.expect(TokenKind::RBrace, "`}`")?.span;
                    let span = expr.span.merge(end);
                    expr = Expr {
                        kind: ExprKind::StructUpdate {
                            base: Box::new(expr),
                            updates,
                        },
                        span,
                    };
                }
                _ => break,
            }
        }

        Ok(expr)
    }

    pub(crate) fn is_simd_type_alias(name: &str) -> bool {
        matches!(
            name,
            "u8x16"
                | "u8x32"
                | "i8x16"
                | "i8x32"
                | "i32x4"
                | "i32x8"
                | "u32x4"
                | "u32x8"
                | "i64x2"
                | "i64x4"
                | "u64x2"
                | "u64x4"
                | "f16x8"
                | "bf16x8"
                | "f32x4"
                | "f32x8"
                | "f64x2"
                | "f64x4"
        )
    }

    pub(crate) fn looks_like_type_arg_start(&self) -> bool {
        match &self.peek_at(1).kind {
            TokenKind::Ident(s) => {
                if s == "any"
                    || Self::is_simd_type_alias(s)
                    || s.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                {
                    return true;
                }
                // Module-qualified type path such as `kvm_abi.KvmCpuidEntry2` or `vmm.VmConfig`
                // (lowercase module path segments ending in an uppercase type identifier).
                let mut k = 2usize;
                while matches!(
                    self.peek_at(k).kind,
                    TokenKind::Dot | TokenKind::ColonColon
                ) {
                    if let TokenKind::Ident(seg) = &self.peek_at(k + 1).kind {
                        if seg.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                            return true;
                        }
                        k += 2;
                    } else {
                        break;
                    }
                }
                false
            }
            TokenKind::LParen | TokenKind::KwMut => true,
            _ => false,
        }
    }

    pub(crate) fn bracket_follower(&self) -> Option<&TokenKind> {
        if !matches!(self.peek_kind(), TokenKind::LBracket) {
            return None;
        }
        let mut depth = 0usize;
        let mut idx = self.pos;
        while idx < self.tokens.len() {
            match self.tokens[idx].kind {
                TokenKind::LBracket => depth += 1,
                TokenKind::RBracket => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return self.tokens.get(idx + 1).map(|t| &t.kind);
                    }
                }
                TokenKind::Eof | TokenKind::Newline | TokenKind::Semi => return None,
                _ => {}
            }
            idx += 1;
        }
        None
    }

    pub(crate) fn looks_like_fn_type_args(&self) -> bool {
        if !self.looks_like_type_arg_start() {
            return false;
        }
        matches!(
            self.bracket_follower(),
            Some(TokenKind::LParen | TokenKind::KwDo | TokenKind::LBrace)
        )
    }

    pub(crate) fn looks_like_type_inst_brackets(&self) -> bool {
        if !self.looks_like_type_arg_start() {
            return false;
        }
        matches!(
            self.bracket_follower(),
            Some(TokenKind::Dot | TokenKind::ColonColon | TokenKind::LParen)
        )
    }

    pub(crate) fn parse_call_args(&mut self) -> Result<(Vec<Arg>, Option<Block>, Span), ()> {
        self.expect(TokenKind::LParen, "`(`")?;
        self.skip_only_newlines();
        let mut args = Vec::new();
        let mut sym_block = None;
        while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
            let astart = self.peek().span;
            // Symbol-to-proc shorthand: `&:method` (e.g. `users.map(&:name)`, `users.select(&:active?)`)
            if matches!(self.peek_kind(), TokenKind::Amp)
                && matches!(self.peek_at(1).kind, TokenKind::Colon)
            {
                let amp_span = self.bump().span; // `&`
                self.bump(); // `:`
                let (method, mspan) = self.expect_ident_like("method name after `&:`")?;
                let blk_span = amp_span.merge(mspan);
                let blk = Block {
                    params: vec!["__it".to_string()],
                    body: vec![Stmt {
                        attrs: Vec::new(),
                        kind: StmtKind::Expr(Expr {
                            kind: ExprKind::FieldAccess {
                                base: Box::new(Expr {
                                    kind: ExprKind::Ident("__it".to_string()),
                                    span: blk_span,
                                }),
                                field: method,
                                safe_nav: false,
                            },
                            span: blk_span,
                        }),
                        span: blk_span,
                    }],
                    span: blk_span,
                };
                if sym_block.is_some() {
                    self.errors.push(
                        Diagnostic::new("duplicate `&:method` block argument", blk_span)
                            .with_code("P0015")
                            .with_label("a call accepts at most one `&:method` block")
                            .with_help("remove the extra `&:method` argument"),
                    );
                }
                sym_block = Some(blk);
            } else {
                let (name, value) = if self.peek().as_ident_like().is_some()
                    && matches!(self.peek_at(1).kind, TokenKind::Colon)
                {
                    let (k, kspan) = self.expect_ident_like("argument name")?;
                    self.bump(); // `:`
                    self.skip_only_newlines();
                    // Named argument shorthand: `User.new(id:, name:, role:)` -> `id: id, name: name, role: role`
                    let v = if matches!(self.peek_kind(), TokenKind::Comma | TokenKind::RParen) {
                        Expr {
                            kind: ExprKind::Ident(k.clone()),
                            span: kspan,
                        }
                    } else {
                        self.parse_expr()?
                    };
                    (Some(k), v)
                } else {
                    let v = self.parse_expr()?;
                    (None, v)
                };
                let span = astart.merge(value.span);
                args.push(Arg { name, value, span });
            }
            self.skip_only_newlines();
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                self.skip_only_newlines();
            } else {
                break;
            }
        }
        let end = self.expect(TokenKind::RParen, "`)`")?.span;
        Ok((args, sym_block, end))
    }

    pub(crate) fn looks_like_map_literal(&self) -> bool {
        if !matches!(self.peek_kind(), TokenKind::LBrace) {
            return false;
        }
        let mut idx = self.pos + 1;
        while matches!(
            self.tokens.get(idx).map(|t| &t.kind),
            Some(TokenKind::Newline)
        ) {
            idx += 1;
        }
        // In postfix position, `{}` is an empty block, `{ |...| }` or `{ || ... }` is a block.
        if matches!(
            self.tokens.get(idx).map(|t| &t.kind),
            Some(TokenKind::RBrace | TokenKind::Pipe | TokenKind::PipePipe | TokenKind::Eof) | None
        ) {
            return false;
        }
        // Scan forward at nesting depth 0 looking for `=>` before `,`, `;`, `}`, or EOF.
        let mut depth = 0usize;
        while let Some(tok) = self.tokens.get(idx) {
            match tok.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                TokenKind::RBrace => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                TokenKind::FatArrow if depth == 0 => return true,
                TokenKind::Comma | TokenKind::Semi | TokenKind::Eof if depth == 0 => return false,
                _ => {}
            }
            idx += 1;
        }
        false
    }

    pub(crate) fn parse_opt_trailing_block(&mut self) -> Result<Option<Block>, ()> {
        if matches!(self.peek_kind(), TokenKind::KwDo)
            || (matches!(self.peek_kind(), TokenKind::LBrace) && !self.looks_like_map_literal())
        {
            Ok(Some(self.parse_trailing_block()?))
        } else {
            Ok(None)
        }
    }

    pub(crate) fn parse_trailing_block(&mut self) -> Result<Block, ()> {
        let start = self.peek().span;
        let is_brace = if matches!(self.peek_kind(), TokenKind::LBrace) {
            self.bump();
            true
        } else {
            self.expect(TokenKind::KwDo, "`do`")?;
            false
        };

        let mut params = Vec::new();
        let mut has_explicit_params = false;
        if matches!(self.peek_kind(), TokenKind::PipePipe) {
            has_explicit_params = true;
            self.bump();
        } else if matches!(self.peek_kind(), TokenKind::Pipe) {
            has_explicit_params = true;
            self.bump();
            while !matches!(self.peek_kind(), TokenKind::Pipe | TokenKind::Eof) {
                if matches!(self.peek_kind(), TokenKind::KwMut | TokenKind::KwTake) {
                    self.bump();
                }
                let (p, _) = self.expect_ident("block parameter")?;
                params.push(p);
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(TokenKind::Pipe, "`|`")?;
        }

        let body = self.parse_block_until_end()?;
        let end = if is_brace {
            self.expect(TokenKind::RBrace, "`}`")?.span
        } else {
            self.expect(TokenKind::KwEnd, "`end`")?.span
        };

        // Implicit `it` parameter in single-arg blocks with no explicit `|params|`
        if !has_explicit_params && block_references_unbound_it(&body) {
            params.push("it".to_string());
        }

        Ok(Block {
            params,
            body,
            span: start.merge(end),
        })
    }
}
