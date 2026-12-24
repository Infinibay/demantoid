mod postfix;
mod primary;

use demantoid_ast::*;
use demantoid_lexer::TokenKind;

use crate::parser::Parser;

impl Parser {
    // ==================== Expressions (Pratt) ====================

    pub(crate) fn parse_expr(&mut self) -> Result<Expr, ()> {
        let expr = self.parse_prec(1)?;
        if matches!(self.peek_kind(), TokenKind::KwOr) {
            self.parse_or_control(expr)
        } else {
            Ok(expr)
        }
    }

    pub(crate) fn parse_or_control(&mut self, expr: Expr) -> Result<Expr, ()> {
        self.bump();
        let fallback = match self.peek_kind() {
                TokenKind::KwReturn => {
                    self.bump();
                    let val = if self.at_term()
                        || matches!(
                            self.peek_kind(),
                            TokenKind::KwIf
                                | TokenKind::KwUnless
                                | TokenKind::KwEnd
                                | TokenKind::KwElse
                                | TokenKind::KwElsif
                                | TokenKind::KwWhen
                                | TokenKind::RBrace
                        ) {
                        None
                    } else {
                        Some(Box::new(self.parse_expr()?))
                    };
                    OrFallback::Return(val)
                }
                TokenKind::KwNext => {
                    self.bump();
                    OrFallback::Next
                }
                TokenKind::KwBreak => {
                    self.bump();
                    OrFallback::Break
                }
                TokenKind::KwDo if !self.forbid_trailing_block => {
                    self.bump();
                    let body = self.parse_block_until_end()?;
                    self.expect(TokenKind::KwEnd, "`end` for `or do` block")?;
                    OrFallback::Block(body)
                }
                _ => OrFallback::Expr(Box::new(self.parse_expr()?)),
            };
        let end = self.tokens[self.pos.saturating_sub(1)].span;
        let span = expr.span.merge(end);
        Ok(Expr {
            kind: ExprKind::OrControl {
                expr: Box::new(expr),
                fallback,
            },
            span,
        })
    }

    pub(crate) fn infix_bp(kind: &TokenKind) -> Option<(u8, u8)> {
        let bp = match kind {
            TokenKind::Implies => (2, 1),   // right-assoc
            TokenKind::PipeGt => (3, 4),    // left-assoc: low precedence above `=`/`or`, below `??`/`||`
            TokenKind::Question => (6, 5),  // right-assoc ternary `? :`
            TokenKind::QuestionQ => (8, 7), // right-assoc `??`
            TokenKind::PipePipe => (9, 10),
            TokenKind::AmpAmp => (11, 12),
            TokenKind::EqEq
            | TokenKind::BangEq
            | TokenKind::Lt
            | TokenKind::Le
            | TokenKind::Gt
            | TokenKind::Ge
            | TokenKind::KwIn => (13, 14),
            TokenKind::DotDot | TokenKind::DotDotEq | TokenKind::DotDotDot => (15, 16),
            TokenKind::Pipe => (17, 18),
            TokenKind::Caret => (19, 20),
            TokenKind::Amp => (21, 22),
            TokenKind::Shl | TokenKind::Shr => (23, 24),
            TokenKind::Plus | TokenKind::Minus => (25, 26),
            TokenKind::Star | TokenKind::Slash | TokenKind::Percent => (27, 28),
            _ => return None,
        };
        Some(bp)
    }

    pub(crate) fn is_chainable_cmp(kind: &TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::EqEq
                | TokenKind::BangEq
                | TokenKind::Lt
                | TokenKind::Le
                | TokenKind::Gt
                | TokenKind::Ge
        )
    }

    pub(crate) fn token_to_binop(kind: &TokenKind) -> Option<BinOp> {
        Some(match kind {
            TokenKind::Implies => BinOp::Implies,
            TokenKind::QuestionQ => BinOp::Coalesce,
            TokenKind::PipePipe => BinOp::Or,
            TokenKind::AmpAmp => BinOp::And,
            TokenKind::EqEq => BinOp::Eq,
            TokenKind::BangEq => BinOp::Ne,
            TokenKind::Lt => BinOp::Lt,
            TokenKind::Le => BinOp::Le,
            TokenKind::Gt => BinOp::Gt,
            TokenKind::Ge => BinOp::Ge,
            TokenKind::KwIn => BinOp::In,
            TokenKind::Pipe => BinOp::BitOr,
            TokenKind::Caret => BinOp::BitXor,
            TokenKind::Amp => BinOp::BitAnd,
            TokenKind::Shl => BinOp::Shl,
            TokenKind::Shr => BinOp::Shr,
            TokenKind::Plus => BinOp::Add,
            TokenKind::Minus => BinOp::Sub,
            TokenKind::Star => BinOp::Mul,
            TokenKind::Slash => BinOp::Div,
            TokenKind::Percent => BinOp::Rem,
            _ => return None,
        })
    }

    pub(crate) fn parse_prec(&mut self, min_bp: u8) -> Result<Expr, ()> {
        if !self.enter_depth() {
            return Err(());
        }
        let res = self.parse_prec_inner(min_bp);
        self.depth -= 1;
        res
    }

    pub(crate) fn parse_prec_inner(&mut self, min_bp: u8) -> Result<Expr, ()> {
        let lhs = self.parse_prefix()?;
        self.parse_prec_tail(lhs, min_bp)
    }

    pub(crate) fn parse_prec_tail(&mut self, mut lhs: Expr, min_bp: u8) -> Result<Expr, ()> {
        loop {
            // Allow leading `|>` on continuation lines:
            //   x
            //     |> f(1)
            //     |> g
            if matches!(self.peek_kind(), TokenKind::Newline) && min_bp <= 3 {
                let mut look = self.pos;
                while matches!(
                    self.tokens.get(look).map(|t| &t.kind),
                    Some(TokenKind::Newline)
                ) {
                    look += 1;
                }
                if matches!(
                    self.tokens.get(look).map(|t| &t.kind),
                    Some(TokenKind::PipeGt)
                ) {
                    self.pos = look;
                }
            }

            // Two-token `not in` or `!in` -> `!(lhs in rhs)`
            let is_not_in = (matches!(self.peek_kind(), TokenKind::Ident(s) if s == "not")
                || matches!(self.peek_kind(), TokenKind::Bang))
                && matches!(self.peek_at(1).kind, TokenKind::KwIn);
            if is_not_in {
                let (l_bp, r_bp) = (13, 14);
                if l_bp < min_bp {
                    break;
                }
                let not_span = self.bump().span;
                self.bump(); // `in`
                self.skip_only_newlines();
                let rhs = self.parse_prec(r_bp)?;
                let inner_span = lhs.span.merge(rhs.span);
                let in_expr = Expr {
                    kind: ExprKind::Binary {
                        op: BinOp::In,
                        left: Box::new(lhs),
                        right: Box::new(rhs),
                    },
                    span: inner_span,
                };
                lhs = Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(in_expr),
                    },
                    span: inner_span.merge(not_span),
                };
                continue;
            }

            let kind = self.peek_kind().clone();
            let Some((l_bp, r_bp)) = Self::infix_bp(&kind) else {
                break;
            };
            if l_bp < min_bp {
                break;
            }

            // Pipeline operator `|>` -> prepend `lhs` to call args (or call `rhs(lhs)`)
            if matches!(kind, TokenKind::PipeGt) {
                self.bump();
                self.skip_only_newlines();
                let rhs = self.parse_prec(r_bp)?;
                let span = lhs.span.merge(rhs.span);
                let first_arg = Arg {
                    name: None,
                    span: lhs.span,
                    value: lhs,
                };
                lhs = match rhs.kind {
                    ExprKind::Call {
                        callee,
                        type_args,
                        mut args,
                        block,
                    } => {
                        args.insert(0, first_arg);
                        Expr {
                            kind: ExprKind::Call {
                                callee,
                                type_args,
                                args,
                                block,
                            },
                            span,
                        }
                    }
                    _ => Expr {
                        kind: ExprKind::Call {
                            callee: Box::new(rhs),
                            type_args: Vec::new(),
                            args: vec![first_arg],
                            block: None,
                        },
                        span,
                    },
                };
                continue;
            }

            // Ternary `cond ? then_expr : else_expr` -> `ExprKind::If`
            if matches!(kind, TokenKind::Question) {
                self.bump();
                self.skip_only_newlines();
                let then_expr = self.parse_prec(1)?;
                self.skip_only_newlines();
                self.expect(TokenKind::Colon, "`:` in ternary expression")?;
                self.skip_only_newlines();
                let else_expr = self.parse_prec(r_bp)?;
                let span = lhs.span.merge(else_expr.span);
                lhs = Expr {
                    kind: ExprKind::If {
                        cond: Box::new(IfCond::Expr(lhs)),
                        then_branch: vec![Stmt {
                            attrs: Vec::new(),
                            span: then_expr.span,
                            kind: StmtKind::Expr(then_expr),
                        }],
                        elsifs: Vec::new(),
                        else_branch: Some(vec![Stmt {
                            attrs: Vec::new(),
                            span: else_expr.span,
                            kind: StmtKind::Expr(else_expr),
                        }]),
                    },
                    span,
                };
                continue;
            }

            // Ranges (`..`, `..=`, and `...`), including half-open `14..`
            if matches!(
                kind,
                TokenKind::DotDot | TokenKind::DotDotEq | TokenKind::DotDotDot
            ) {
                let op_tok = self.bump();
                let inclusive = matches!(kind, TokenKind::DotDot | TokenKind::DotDotEq);
                let end = if matches!(
                    self.peek_kind(),
                    TokenKind::RBracket
                        | TokenKind::RParen
                        | TokenKind::RBrace
                        | TokenKind::Comma
                        | TokenKind::Colon
                        | TokenKind::Newline
                        | TokenKind::Semi
                        | TokenKind::KwEnd
                        | TokenKind::KwThen
                        | TokenKind::Eof
                ) {
                    None
                } else {
                    Some(Box::new(self.parse_prec(r_bp)?))
                };
                let span_end = end.as_ref().map(|e| e.span).unwrap_or(op_tok.span);
                let span = lhs.span.merge(span_end);
                lhs = Expr {
                    kind: ExprKind::Range {
                        start: Some(Box::new(lhs)),
                        end,
                        inclusive,
                    },
                    span,
                };
                continue;
            }

            // Chained comparisons: `a <= b <= c` -> `(a <= b) && (b <= c)`
            if Self::is_chainable_cmp(&kind) {
                let first_op = Self::token_to_binop(&kind).unwrap();
                self.bump();
                self.skip_only_newlines();
                let first_rhs = self.parse_prec(r_bp)?;
                if Self::is_chainable_cmp(self.peek_kind()) {
                    let mut chain: Vec<(BinOp, Expr)> = vec![(first_op, first_rhs)];
                    while Self::is_chainable_cmp(self.peek_kind()) {
                        let next_kind = self.bump().kind;
                        let next_op = Self::token_to_binop(&next_kind).unwrap();
                        self.skip_only_newlines();
                        let next_rhs = self.parse_prec(r_bp)?;
                        chain.push((next_op, next_rhs));
                    }
                    let mut iter = chain.into_iter();
                    let (op0, rhs0) = iter.next().unwrap();
                    let mut prev = rhs0.clone();
                    let mut acc = Expr {
                        span: lhs.span.merge(rhs0.span),
                        kind: ExprKind::Binary {
                            op: op0,
                            left: Box::new(lhs),
                            right: Box::new(rhs0),
                        },
                    };
                    let remaining: Vec<(BinOp, Expr)> = iter.collect();
                    let last_idx = remaining.len().saturating_sub(1);
                    for (idx, (op_i, rhs_i)) in remaining.into_iter().enumerate() {
                        let next_prev = if idx < last_idx {
                            Some(rhs_i.clone())
                        } else {
                            None
                        };
                        let cmp = Expr {
                            span: prev.span.merge(rhs_i.span),
                            kind: ExprKind::Binary {
                                op: op_i,
                                left: Box::new(prev),
                                right: Box::new(rhs_i),
                            },
                        };
                        acc = Expr {
                            span: acc.span.merge(cmp.span),
                            kind: ExprKind::Binary {
                                op: BinOp::And,
                                left: Box::new(acc),
                                right: Box::new(cmp),
                            },
                        };
                        if let Some(np) = next_prev {
                            prev = np;
                        } else {
                            break;
                        }
                    }
                    lhs = acc;
                } else {
                    let span = lhs.span.merge(first_rhs.span);
                    lhs = Expr {
                        kind: ExprKind::Binary {
                            op: first_op,
                            left: Box::new(lhs),
                            right: Box::new(first_rhs),
                        },
                        span,
                    };
                }
                continue;
            }

            let op = Self::token_to_binop(&kind).unwrap();
            self.bump();
            self.skip_only_newlines();
            let rhs = self.parse_prec(r_bp)?;
            let span = lhs.span.merge(rhs.span);
            lhs = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(lhs),
                    right: Box::new(rhs),
                },
                span,
            };
        }

        Ok(lhs)
    }

    pub(crate) fn parse_prefix(&mut self) -> Result<Expr, ()> {
        if !matches!(
            self.peek_kind(),
            TokenKind::Bang
                | TokenKind::Minus
                | TokenKind::KwTry
                | TokenKind::KwTake
                | TokenKind::KwMut
                | TokenKind::DotDot
                | TokenKind::DotDotEq
                | TokenKind::DotDotDot
                | TokenKind::KwYield
                | TokenKind::Pipe
                | TokenKind::PipePipe
                | TokenKind::KwDo
                | TokenKind::Ident(_)
        ) {
            return self.parse_postfix();
        }
        if matches!(self.peek_kind(), TokenKind::Ident(s) if s != "forall") {
            return self.parse_postfix();
        }
        if !self.enter_depth() {
            return Err(());
        }
        let res = self.parse_prefix_inner();
        self.depth -= 1;
        res
    }

    pub(crate) fn parse_prefix_inner(&mut self) -> Result<Expr, ()> {
        let start = self.peek().span;
        match self.peek_kind() {
            TokenKind::Bang => {
                self.bump();
                let expr = self.parse_prefix()?;
                let span = start.merge(expr.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::Minus => {
                self.bump();
                let expr = self.parse_prefix()?;
                let span = start.merge(expr.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::KwTry => {
                self.bump();
                let expr = self.parse_prec(1)?;
                let span = start.merge(expr.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Try,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::KwTake => {
                self.bump();
                let expr = self.parse_prefix()?;
                let span = start.merge(expr.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Take,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::KwMut => {
                self.bump();
                let expr = self.parse_prefix()?;
                let span = start.merge(expr.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Mut,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::DotDot | TokenKind::DotDotEq | TokenKind::DotDotDot => {
                let inclusive = matches!(self.bump().kind, TokenKind::DotDot | TokenKind::DotDotEq);
                let end = self.parse_prec(16)?;
                let span = start.merge(end.span);
                Ok(Expr {
                    kind: ExprKind::Range {
                        start: None,
                        end: Some(Box::new(end)),
                        inclusive,
                    },
                    span,
                })
            }
            TokenKind::KwYield
                if !matches!(self.peek_at(1).kind, TokenKind::LParen)
                    && Self::can_start_yield_arg(&self.peek_at(1).kind) =>
            {
                self.bump();
                let arg = self.parse_prec(1)?;
                let span = start.merge(arg.span);
                Ok(Expr {
                    kind: ExprKind::Yield(vec![arg]),
                    span,
                })
            }
            TokenKind::Pipe | TokenKind::PipePipe => self.parse_lambda(),
            TokenKind::KwDo => self.parse_do_lambda(),
            TokenKind::Ident(s)
                if s == "forall"
                    && matches!(self.peek_at(1).kind, TokenKind::Ident(_))
                    && matches!(self.peek_at(2).kind, TokenKind::KwIn) =>
            {
                self.parse_forall()
            }
            _ => self.parse_postfix(),
        }
    }

    pub(crate) fn can_start_yield_arg(kind: &TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::IntLit(_)
                | TokenKind::FloatLit(_)
                | TokenKind::CharLit(_)
                | TokenKind::KwTrue
                | TokenKind::KwFalse
                | TokenKind::KwNil
                | TokenKind::StringLit(_)
                | TokenKind::StringStart(_)
                | TokenKind::FieldRef(_)
                | TokenKind::Ident(_)
                | TokenKind::Colon
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::Bang
                | TokenKind::Minus
                | TokenKind::KwTry
                | TokenKind::KwTake
                | TokenKind::KwMut
                | TokenKind::DotDot
                | TokenKind::DotDotEq
                | TokenKind::DotDotDot
                | TokenKind::Pipe
                | TokenKind::PipePipe
                | TokenKind::KwMatch
                | TokenKind::KwCase
                | TokenKind::KwYield
        )
    }

    pub(crate) fn parse_do_lambda(&mut self) -> Result<Expr, ()> {
        let start = self.expect(TokenKind::KwDo, "`do`")?.span;
        let mut params = Vec::new();
        let mut param_types = Vec::new();
        if matches!(self.peek_kind(), TokenKind::PipePipe) {
            self.bump();
        } else if matches!(self.peek_kind(), TokenKind::Pipe) {
            self.bump();
            while !matches!(self.peek_kind(), TokenKind::Pipe | TokenKind::Eof) {
                let (p, _) = self.expect_ident("block parameter")?;
                let pty = if matches!(self.peek_kind(), TokenKind::Colon) {
                    self.bump();
                    Some(self.parse_type()?)
                } else {
                    None
                };
                params.push(p);
                param_types.push(pty);
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(TokenKind::Pipe, "`|`")?;
        }
        let stmts = self.parse_block_until_end()?;
        let end = self.expect(TokenKind::KwEnd, "`end` for `do` block")?.span;
        let span = start.merge(end);
        Ok(Expr {
            kind: ExprKind::Lambda {
                params,
                param_types,
                ret_ty: None,
                body: Box::new(Expr {
                    kind: ExprKind::Nil,
                    span,
                }),
                block_body: Some(stmts),
            },
            span,
        })
    }

    pub(crate) fn parse_lambda(&mut self) -> Result<Expr, ()> {
        let mut params = Vec::new();
        let mut param_types = Vec::new();
        let start = if matches!(self.peek_kind(), TokenKind::PipePipe) {
            self.bump().span
        } else {
            let s = self.expect(TokenKind::Pipe, "`|`")?.span;
            while !matches!(self.peek_kind(), TokenKind::Pipe | TokenKind::Eof) {
                let (p, _) = self.expect_ident("lambda parameter")?;
                let pty = if matches!(self.peek_kind(), TokenKind::Colon) {
                    self.bump();
                    Some(self.parse_type()?)
                } else {
                    None
                };
                params.push(p);
                param_types.push(pty);
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(TokenKind::Pipe, "`|`")?;
            s
        };

        let ret_ty = if matches!(self.peek_kind(), TokenKind::Arrow) {
            self.bump();
            Some(self.parse_type()?)
        } else {
            None
        };

        if matches!(self.peek_kind(), TokenKind::KwDo) {
            self.bump();
            let stmts = self.parse_block_until_end()?;
            let end = self.expect(TokenKind::KwEnd, "`end` for lambda block")?.span;
            let span = start.merge(end);
            Ok(Expr {
                kind: ExprKind::Lambda {
                    params,
                    param_types,
                    ret_ty,
                    body: Box::new(Expr {
                        kind: ExprKind::Nil,
                        span,
                    }),
                    block_body: Some(stmts),
                },
                span,
            })
        } else {
            let body = self.parse_expr()?;
            let span = start.merge(body.span);
            Ok(Expr {
                kind: ExprKind::Lambda {
                    params,
                    param_types,
                    ret_ty,
                    body: Box::new(body),
                    block_body: None,
                },
                span,
            })
        }
    }

    pub(crate) fn parse_forall(&mut self) -> Result<Expr, ()> {
        let start = self.bump().span; // `forall`
        let (var, _) = self.expect_ident("quantifier variable")?;
        self.expect(TokenKind::KwIn, "`in` after `forall` variable")?;
        let domain = self.parse_expr()?;
        self.expect(TokenKind::Colon, "`:` after `forall` domain")?;
        let body = self.parse_expr()?;
        let span = start.merge(body.span);
        Ok(Expr {
            kind: ExprKind::Forall {
                var,
                domain: Box::new(domain),
                body: Box::new(body),
            },
            span,
        })
    }
}
