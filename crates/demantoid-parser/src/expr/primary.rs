use demantoid_ast::*;
use demantoid_lexer::{Token, TokenKind};

use crate::parser::Parser;

impl Parser {
    pub(crate) fn parse_primary(&mut self) -> Result<Expr, ()> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::IntLit(s) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::IntLit(s),
                    span: tok.span,
                })
            }
            TokenKind::FloatLit(s) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::FloatLit(s),
                    span: tok.span,
                })
            }
            TokenKind::CharLit(c) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::CharLit(c),
                    span: tok.span,
                })
            }
            TokenKind::KwTrue => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::BoolLit(true),
                    span: tok.span,
                })
            }
            TokenKind::KwFalse => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::BoolLit(false),
                    span: tok.span,
                })
            }
            TokenKind::KwNil => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Nil,
                    span: tok.span,
                })
            }
            TokenKind::StringLit(s) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::StringLit(s),
                    span: tok.span,
                })
            }
            TokenKind::StringStart(prefix) => self.parse_interpolated_string(prefix, tok.span),
            TokenKind::FieldRef(name) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::FieldRef(name),
                    span: tok.span,
                })
            }
            TokenKind::Colon => {
                self.bump();
                let (sym, end) = self.expect_ident_like("symbol name")?;
                Ok(Expr {
                    kind: ExprKind::Symbol(sym),
                    span: tok.span.merge(end),
                })
            }
            TokenKind::Ident(ref s)
                if s == "asm" && matches!(self.peek_at(1).kind, TokenKind::LParen) =>
            {
                let start = tok.span;
                self.bump(); // `asm`
                self.expect(TokenKind::LParen, "`(` after `asm`")?;
                self.skip_only_newlines();
                let template = match self.peek_kind().clone() {
                    TokenKind::StringLit(t) => {
                        self.bump();
                        t
                    }
                    _ => {
                        self.errors.push(
                            Diagnostic::new(
                                "`asm(...)` expects a string literal instruction template as its first argument",
                                self.peek().span,
                            )
                            .with_code("P0020"),
                        );
                        return Err(());
                    }
                };
                let mut operands = Vec::new();
                let mut clobbers = Vec::new();
                let mut att_syntax = false;
                let mut volatile = true;

                self.skip_only_newlines();
                while matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    self.skip_only_newlines();
                    if matches!(self.peek_kind(), TokenKind::RParen) {
                        break;
                    }
                    if matches!(self.peek_kind(), TokenKind::KwIn) || self.at_ident("in") {
                        self.bump();
                        self.expect(TokenKind::LParen, "`(` after `in`")?;
                        let reg = match self.peek_kind().clone() {
                            TokenKind::Ident(r) | TokenKind::StringLit(r) => {
                                self.bump();
                                r
                            }
                            _ => {
                                self.errors.push(
                                    Diagnostic::new("expected register class (`reg`) or register name (`\"dx\"`)", self.peek().span)
                                        .with_code("P0020"),
                                );
                                return Err(());
                            }
                        };
                        self.expect(TokenKind::RParen, "`)` after register spec")?;
                        let (name, _) = self.expect_ident("operand name")?;
                        self.expect(TokenKind::Colon, "`:` after operand name")?;
                        let expr = self.parse_expr()?;
                        operands.push(AsmOperand::In { name, reg, expr });
                    } else if self.at_ident("out") {
                        self.bump();
                        self.expect(TokenKind::LParen, "`(` after `out`")?;
                        let reg = match self.peek_kind().clone() {
                            TokenKind::Ident(r) | TokenKind::StringLit(r) => {
                                self.bump();
                                r
                            }
                            _ => {
                                self.errors.push(
                                    Diagnostic::new("expected register class (`reg`) or register name (`\"al\"`)", self.peek().span)
                                        .with_code("P0020"),
                                );
                                return Err(());
                            }
                        };
                        self.expect(TokenKind::RParen, "`)` after register spec")?;
                        let (name, _) = self.expect_ident("output operand name")?;
                        self.expect(TokenKind::Colon, "`:` before output operand type")?;
                        let ty = self.parse_type()?;
                        operands.push(AsmOperand::Out { name, reg, ty });
                    } else if self.at_ident("clobbers") {
                        self.bump();
                        self.expect(TokenKind::Colon, "`:` after `clobbers`")?;
                        self.expect(TokenKind::LBracket, "`[` for clobbers list")?;
                        while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
                            if matches!(self.peek_kind(), TokenKind::Colon) {
                                self.bump();
                            }
                            match self.peek_kind().clone() {
                                TokenKind::StringLit(c) | TokenKind::Ident(c) => {
                                    self.bump();
                                    clobbers.push(c);
                                }
                                _ => break,
                            }
                            if matches!(self.peek_kind(), TokenKind::Comma) {
                                self.bump();
                            }
                        }
                        self.expect(TokenKind::RBracket, "`]` after clobbers list")?;
                    } else if self.at_ident("options") {
                        self.bump();
                        self.expect(TokenKind::Colon, "`:` after `options`")?;
                        self.expect(TokenKind::LBracket, "`[` for options list")?;
                        while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
                            if matches!(self.peek_kind(), TokenKind::Colon) {
                                self.bump();
                            }
                            match self.peek_kind().clone() {
                                TokenKind::StringLit(opt) | TokenKind::Ident(opt) => {
                                    self.bump();
                                    match opt.as_str() {
                                        "att_syntax" => att_syntax = true,
                                        "intel_syntax" => att_syntax = false,
                                        "pure" | "nomem" => volatile = false,
                                        _ => {}
                                    }
                                }
                                _ => break,
                            }
                            if matches!(self.peek_kind(), TokenKind::Comma) {
                                self.bump();
                            }
                        }
                        self.expect(TokenKind::RBracket, "`]` after options list")?;
                    } else {
                        self.errors.push(
                            Diagnostic::new(
                                "expected `in(...)`, `out(...)`, `clobbers: [...]`, or `options: [...]` in `asm(...)`",
                                self.peek().span,
                            )
                            .with_code("P0020"),
                        );
                        return Err(());
                    }
                    self.skip_only_newlines();
                }
                let end = self.expect(TokenKind::RParen, "`)` closing `asm(...)`")?.span;
                Ok(Expr {
                    kind: ExprKind::InlineAsm(InlineAsmExpr {
                        template,
                        operands,
                        clobbers,
                        att_syntax,
                        volatile,
                    }),
                    span: start.merge(end),
                })
            }
            TokenKind::Ident(ref s)
                if s == "saturating"
                    && matches!(self.peek_at(1).kind, TokenKind::LBrace | TokenKind::KwDo) =>
            {
                self.bump();
                let (body, end) = self.parse_braced_or_do_body()?;
                Ok(Expr {
                    kind: ExprKind::SaturatingBlock { body },
                    span: tok.span.merge(end),
                })
            }
            TokenKind::Ident(ref s)
                if s == "fast_math"
                    && matches!(self.peek_at(1).kind, TokenKind::LBrace | TokenKind::KwDo) =>
            {
                self.bump();
                let (body, end) = self.parse_braced_or_do_body()?;
                Ok(Expr {
                    kind: ExprKind::FastMathBlock { body },
                    span: tok.span.merge(end),
                })
            }
            TokenKind::Ident(ref s)
                if s == "dispatch"
                    && matches!(&self.peek_at(1).kind, TokenKind::Ident(k) if k == "cpu") =>
            {
                self.parse_dispatch_cpu(tok.span)
            }
            TokenKind::Ident(ref s)
                if s == "dispatch"
                    && matches!(&self.peek_at(1).kind, TokenKind::Ident(k) if k == "gpu") =>
            {
                self.parse_dispatch_gpu(tok.span)
            }
            TokenKind::Ident(ref s)
                if s == "trusted"
                    && matches!(
                        self.peek_at(1).kind,
                        TokenKind::LParen | TokenKind::LBrace | TokenKind::KwDo
                    ) =>
            {
                self.bump();
                let reason = self.parse_opt_trusted_reason()?;
                let (body, end) = self.parse_braced_or_do_body()?;
                Ok(Expr {
                    kind: ExprKind::TrustedBlock {
                        reason: if reason.is_empty() {
                            None
                        } else {
                            Some(reason)
                        },
                        body,
                    },
                    span: tok.span.merge(end),
                })
            }
            TokenKind::Ident(s) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Ident(s),
                    span: tok.span,
                })
            }
            TokenKind::LParen => self.parse_paren_expr(tok.span),
            TokenKind::LBracket => self.parse_array_lit(tok.span),
            TokenKind::LBrace => self.parse_map_lit(),
            TokenKind::KwIf => self.parse_if_expr(),
            TokenKind::KwMatch | TokenKind::KwCase => self.parse_match_expr(),
            TokenKind::KwYield => self.parse_yield_expr(),
            _ => {
                let prev_is_eqeq = self
                    .pos
                    .checked_sub(1)
                    .and_then(|i| self.tokens.get(i))
                    .is_some_and(|t| t.kind == TokenKind::EqEq);
                if matches!(tok.kind, TokenKind::Eq) && prev_is_eqeq {
                    self.errors.push(
                        Diagnostic::new("Demantoid uses `==` for equality, not `===`", tok.span)
                            .with_code("P0020")
                            .with_label("unexpected extra `=`")
                            .with_help("replace `===` with `==`")
                            .with_fix_it(tok.span, "", "remove extra `=`"),
                    );
                } else {
                    let found = crate::parser::display_token(&tok.kind);
                    let mut diag = Diagnostic::new(
                        format!("expected expression, found {found}"),
                        tok.span,
                    )
                    .with_code("P0008")
                    .with_label("expected an expression here");
                    if matches!(tok.kind, TokenKind::KwEnd | TokenKind::Eof) {
                        diag = diag.with_help("check for an incomplete expression or missing operand before this");
                    }
                    self.errors.push(diag);
                }
                Err(())
            }
        }
    }

    pub(crate) fn parse_dispatch_cpu(&mut self, start_span: Span) -> Result<Expr, ()> {
        self.bump(); // `dispatch`
        self.bump(); // `cpu`
        self.skip_newlines();
        let mut arms = Vec::new();
        let mut fallback = Vec::new();
        while matches!(self.peek_kind(), TokenKind::KwWhen) {
            let arm_start = self.bump().span; // `when`
            let (arch, mut arm_end) =
                self.expect_ident("target architecture (`x86_64` or `aarch64`)")?;
            let mut features = Vec::new();
            if matches!(self.peek_kind(), TokenKind::LParen) {
                self.bump();
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    match self.peek_kind().clone() {
                        TokenKind::StringLit(fstr) => {
                            self.bump();
                            for part in fstr.split(',') {
                                let p = part.trim();
                                if !p.is_empty() {
                                    features.push(p.to_string());
                                }
                            }
                        }
                        _ => {
                            let (fident, _) =
                                self.expect_ident_like("CPU feature name")?;
                            features.push(fident);
                        }
                    }
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                arm_end = self.expect(TokenKind::RParen, "`)` after CPU features")?.span;
            }
            let body = if matches!(self.peek_kind(), TokenKind::KwThen) {
                self.bump();
                let e = self.parse_expr()?;
                arm_end = e.span;
                self.skip_newlines();
                vec![Stmt {
                    attrs: Vec::new(),
                    span: e.span,
                    kind: StmtKind::Expr(e),
                }]
            } else {
                self.skip_newlines();
                let mut stmts = Vec::new();
                while !matches!(
                    self.peek_kind(),
                    TokenKind::KwWhen
                        | TokenKind::KwElse
                        | TokenKind::KwEnd
                        | TokenKind::Eof
                ) {
                    let st = self.parse_stmt()?;
                    arm_end = st.span;
                    stmts.push(st);
                    self.skip_newlines();
                }
                stmts
            };
            arms.push(CpuDispatchArm {
                arch,
                features,
                body,
                span: arm_start.merge(arm_end),
            });
        }
        if matches!(self.peek_kind(), TokenKind::KwElse) {
            self.bump();
            self.skip_newlines();
            while !matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
                fallback.push(self.parse_stmt()?);
                self.skip_newlines();
            }
        }
        let end = self.expect(TokenKind::KwEnd, "`end` closing `dispatch cpu`")?.span;
        Ok(Expr {
            kind: ExprKind::DispatchCpu { arms, fallback },
            span: start_span.merge(end),
        })
    }

    pub(crate) fn parse_dispatch_gpu(&mut self, start_span: Span) -> Result<Expr, ()> {
        self.bump(); // `dispatch`
        self.bump(); // `gpu`
        self.skip_newlines();
        let mut arms = Vec::new();
        let mut fallback = Vec::new();
        while matches!(self.peek_kind(), TokenKind::KwWhen) {
            let arm_start = self.bump().span; // `when`
            let mut arm_end;
            let mut capabilities = Vec::new();
            // Accept `when cap("matrix_bf16", "fp8")`, `when capability(...)`,
            // `when "matrix_bf16", "fp8"`, or `when matrix_bf16`.
            if matches!(self.peek_kind(), TokenKind::Ident(s) if s == "cap" || s == "capability")
                && matches!(self.peek_at(1).kind, TokenKind::LParen)
            {
                self.bump(); // `cap` / `capability`
                self.bump(); // `(`
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    match self.peek_kind().clone() {
                        TokenKind::StringLit(cstr) => {
                            self.bump();
                            for part in cstr.split(',') {
                                let p = part.trim();
                                if !p.is_empty() {
                                    capabilities.push(p.to_string());
                                }
                            }
                        }
                        TokenKind::Colon => {
                            self.bump();
                            let (cident, _) = self.expect_ident_like("GPU capability name")?;
                            capabilities.push(cident);
                        }
                        _ => {
                            let (cident, _) = self.expect_ident_like("GPU capability name")?;
                            capabilities.push(cident);
                        }
                    }
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                arm_end = self.expect(TokenKind::RParen, "`)` after GPU capabilities")?.span;
            } else {
                loop {
                    match self.peek_kind().clone() {
                        TokenKind::StringLit(cstr) => {
                            arm_end = self.bump().span;
                            for part in cstr.split(',') {
                                let p = part.trim();
                                if !p.is_empty() {
                                    capabilities.push(p.to_string());
                                }
                            }
                        }
                        TokenKind::Colon => {
                            self.bump();
                            let (cident, sp) = self.expect_ident_like("GPU capability name")?;
                            arm_end = sp;
                            capabilities.push(cident);
                        }
                        _ => {
                            let (cident, sp) = self.expect_ident_like("GPU capability name")?;
                            arm_end = sp;
                            capabilities.push(cident);
                        }
                    }
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
            }
            let body = if matches!(self.peek_kind(), TokenKind::KwThen) {
                self.bump();
                let e = self.parse_expr()?;
                arm_end = e.span;
                self.skip_newlines();
                vec![Stmt {
                    attrs: Vec::new(),
                    span: e.span,
                    kind: StmtKind::Expr(e),
                }]
            } else {
                self.skip_newlines();
                let mut stmts = Vec::new();
                while !matches!(
                    self.peek_kind(),
                    TokenKind::KwWhen
                        | TokenKind::KwElse
                        | TokenKind::KwEnd
                        | TokenKind::Eof
                ) {
                    let st = self.parse_stmt()?;
                    arm_end = st.span;
                    stmts.push(st);
                    self.skip_newlines();
                }
                stmts
            };
            arms.push(GpuDispatchArm {
                capabilities,
                body,
                span: arm_start.merge(arm_end),
            });
        }
        if matches!(self.peek_kind(), TokenKind::KwElse) {
            self.bump();
            self.skip_newlines();
            while !matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
                fallback.push(self.parse_stmt()?);
                self.skip_newlines();
            }
        }
        let end = self.expect(TokenKind::KwEnd, "`end` closing `dispatch gpu`")?.span;
        Ok(Expr {
            kind: ExprKind::DispatchGpu { arms, fallback },
            span: start_span.merge(end),
        })
    }

    pub(crate) fn parse_paren_expr(&mut self, start_span: Span) -> Result<Expr, ()> {
        self.bump();
        self.skip_only_newlines();
        if matches!(self.peek_kind(), TokenKind::RParen) {
            let end = self.bump().span;
            return Ok(Expr {
                kind: ExprKind::Tuple(Vec::new()),
                span: start_span.merge(end),
            });
        }
        let first = self.parse_expr()?;
        if matches!(self.peek_kind(), TokenKind::Eq) {
            let eq_span = self.bump().span;
            let _ = self.parse_expr()?;
            let end = self.expect(TokenKind::RParen, "`)`")?.span;
            self.errors.push(
                Diagnostic::new(
                    "assignment `=` is not allowed inside parentheses; use `==` for equality or a statement block for assignment",
                    eq_span,
                )
                .with_code("P0009")
                .with_label("`=` is assignment, not comparison")
                .with_help("use `==` to compare values, or move the assignment into its own statement"),
            );
            return Ok(Expr {
                kind: ExprKind::Tuple(Vec::new()),
                span: start_span.merge(end),
            });
        }
        if matches!(self.peek_kind(), TokenKind::Comma) {
            let mut elems = vec![first];
            while matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                self.skip_only_newlines();
                if matches!(self.peek_kind(), TokenKind::RParen) {
                    break;
                }
                elems.push(self.parse_expr()?);
            }
            let end = self.expect(TokenKind::RParen, "`)`")?.span;
            Ok(Expr {
                kind: ExprKind::Tuple(elems),
                span: start_span.merge(end),
            })
        } else {
            let end = self.expect(TokenKind::RParen, "`)`")?.span;
            Ok(Expr {
                kind: first.kind,
                span: start_span.merge(end),
            })
        }
    }

    pub(crate) fn parse_array_lit(&mut self, start_span: Span) -> Result<Expr, ()> {
        self.bump();
        self.skip_only_newlines();
        let mut elems = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
            if matches!(self.peek_kind(), TokenKind::DotDotDot) {
                let sstart = self.bump().span;
                let inner = self.parse_expr()?;
                let span = sstart.merge(inner.span);
                elems.push(Expr {
                    kind: ExprKind::Spread(Box::new(inner)),
                    span,
                });
            } else {
                elems.push(self.parse_expr()?);
            }
            self.skip_only_newlines();
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                self.skip_only_newlines();
            } else {
                break;
            }
        }
        let end = self.expect(TokenKind::RBracket, "`]`")?.span;
        Ok(Expr {
            kind: ExprKind::ArrayLit(elems),
            span: start_span.merge(end),
        })
    }

    pub(crate) fn parse_yield_expr(&mut self) -> Result<Expr, ()> {
        let start = self.bump().span;
        if matches!(self.peek_kind(), TokenKind::LParen) {
            self.bump();
            self.skip_only_newlines();
            let mut args = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                args.push(self.parse_expr()?);
                self.skip_only_newlines();
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    self.skip_only_newlines();
                } else {
                    break;
                }
            }
            let end = self.expect(TokenKind::RParen, "`)`")?.span;
            Ok(Expr {
                kind: ExprKind::Yield(args),
                span: start.merge(end),
            })
        } else {
            Ok(Expr {
                kind: ExprKind::Yield(Vec::new()),
                span: start,
            })
        }
    }

    pub(crate) fn parse_map_lit(&mut self) -> Result<Expr, ()> {
        let start = self.expect(TokenKind::LBrace, "`{`")?.span;
        self.skip_only_newlines();
        let mut entries = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            let key = self.parse_expr()?;
            self.skip_only_newlines();
            self.expect(TokenKind::FatArrow, "`=>` in map literal")?;
            self.skip_only_newlines();
            let val = self.parse_expr()?;
            entries.push((key, val));
            self.skip_only_newlines();
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                self.skip_only_newlines();
            } else {
                break;
            }
        }
        let end = self.expect(TokenKind::RBrace, "`}`")?.span;
        Ok(Expr {
            kind: ExprKind::MapLit(entries),
            span: start.merge(end),
        })
    }

    pub(crate) fn parse_interpolated_string(&mut self, prefix: String, start: Span) -> Result<Expr, ()> {
        self.bump(); // consume StringStart
        let mut parts = Vec::new();
        if !prefix.is_empty() {
            parts.push(StringPart::Literal(prefix));
        }

        loop {
            let expr = self.parse_expr()?;
            parts.push(StringPart::Expr(expr));

            match self.peek().clone() {
                Token {
                    kind: TokenKind::StringMid(mid),
                    ..
                } => {
                    self.bump();
                    if !mid.is_empty() {
                        parts.push(StringPart::Literal(mid));
                    }
                }
                Token {
                    kind: TokenKind::StringEnd(suffix),
                    span,
                } => {
                    self.bump();
                    if !suffix.is_empty() {
                        parts.push(StringPart::Literal(suffix));
                    }
                    return Ok(Expr {
                        kind: ExprKind::InterpolatedString(parts),
                        span: start.merge(span),
                    });
                }
                other => {
                    let found = crate::parser::display_token(&other.kind);
                    self.errors.push(
                        Diagnostic::new(
                            format!("expected closing `}}` in string interpolation, found {found}"),
                            other.span,
                        )
                        .with_code("P0010")
                        .with_label("expected `}` to close `#{...}` interpolation")
                        .with_help("close every `#{expr}` interpolation inside a string with `}`"),
                    );
                    return Err(());
                }
            }
        }
    }

    pub(crate) fn parse_if_expr(&mut self) -> Result<Expr, ()> {
        let start = self.expect(TokenKind::KwIf, "`if`")?.span;
        let cond = self.parse_if_cond()?;
        let then_branch = self.parse_if_branch()?;

        let mut elsifs = Vec::new();
        while matches!(self.peek_kind(), TokenKind::KwElsif) {
            self.bump();
            let c = self.parse_if_cond()?;
            let b = self.parse_if_branch()?;
            elsifs.push((c, b));
        }

        let else_branch = if matches!(self.peek_kind(), TokenKind::KwElse) {
            self.bump();
            Some(self.parse_block_until_end()?)
        } else {
            None
        };

        let end = self.expect(TokenKind::KwEnd, "`end` for if")?.span;
        Ok(Expr {
            kind: ExprKind::If {
                cond: Box::new(cond),
                then_branch,
                elsifs,
                else_branch,
            },
            span: start.merge(end),
        })
    }

    pub(crate) fn parse_if_cond(&mut self) -> Result<IfCond, ()> {
        let saved = self.pos;
        // Try `if a = expr` or `if a, b = expr`
        if matches!(self.peek_kind(), TokenKind::Ident(_))
            && matches!(self.peek_at(1).kind, TokenKind::Eq | TokenKind::Comma)
        {
            let mut names = Vec::new();
            while let TokenKind::Ident(s) = self.peek_kind().clone() {
                self.bump();
                names.push(s);
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            if matches!(self.peek_kind(), TokenKind::Eq) {
                self.bump();
                let value = self.parse_expr()?;
                let pattern = if names.len() == 1 {
                    let n = names.into_iter().next().unwrap();
                    if n == "_" {
                        Pattern::Wildcard
                    } else {
                        Pattern::Ident(n)
                    }
                } else {
                    Pattern::Tuple(
                        names
                            .into_iter()
                            .map(|n| {
                                if n == "_" {
                                    Pattern::Wildcard
                                } else {
                                    Pattern::Ident(n)
                                }
                            })
                            .collect(),
                    )
                };
                return Ok(IfCond::Binding { pattern, value });
            }
            self.pos = saved;
        }
        // Try `if Some(x) = expr`, `if Ok(v) = expr`, `if Enum::Variant(x) = expr`
        if matches!(self.peek_kind(), TokenKind::Ident(_))
            && matches!(self.peek_at(1).kind, TokenKind::LParen | TokenKind::ColonColon)
        {
            let saved_errs = self.errors.len();
            if let Ok(pattern) = self.parse_pattern() {
                if matches!(self.peek_kind(), TokenKind::Eq) {
                    self.bump();
                    let value = self.parse_expr()?;
                    return Ok(IfCond::Binding { pattern, value });
                }
            }
            self.pos = saved;
            self.errors.truncate(saved_errs);
        }
        Ok(IfCond::Expr(self.parse_expr()?))
    }

    pub(crate) fn parse_if_branch(&mut self) -> Result<Vec<Stmt>, ()> {
        if matches!(self.peek_kind(), TokenKind::KwThen) {
            self.bump();
        }
        self.parse_block_until_end()
    }

    pub(crate) fn parse_match_expr(&mut self) -> Result<Expr, ()> {
        let start = if matches!(self.peek_kind(), TokenKind::KwMatch | TokenKind::KwCase) {
            self.bump().span
        } else {
            let found = crate::parser::display_token(self.peek_kind());
            let span = self.peek().span;
            self.errors.push(
                Diagnostic::new(format!("expected `match` or `case`, found {found}"), span)
                    .with_code("P0006")
                    .with_label("expected `match` or `case` here"),
            );
            return Err(());
        };
        let scrutinee = self.parse_expr()?;
        self.skip_newlines();

        let mut arms = Vec::new();
        while matches!(self.peek_kind(), TokenKind::KwWhen) || self.looks_like_attributed_when() {
            let aattrs = self.parse_attributes()?;
            let astart = aattrs
                .first()
                .map(|a| a.span)
                .unwrap_or_else(|| self.peek().span);
            self.expect(TokenKind::KwWhen, "`when`")?;
            let pattern = self.parse_when_pattern()?;
            if matches!(self.peek_kind(), TokenKind::KwThen) {
                self.bump();
            }
            let body = self.parse_block_until_end()?;
            let aend = self.tokens[self.pos.saturating_sub(1)].span;
            arms.push(MatchArm {
                attrs: aattrs,
                pattern,
                body,
                span: astart.merge(aend),
            });
            self.skip_newlines();
        }
        let end = self.expect(TokenKind::KwEnd, "`end` for match")?.span;
        Ok(Expr {
            kind: ExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            span: start.merge(end),
        })
    }
}
