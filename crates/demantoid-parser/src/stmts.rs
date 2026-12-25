use demantoid_ast::*;
use demantoid_lexer::TokenKind;

use crate::parser::Parser;

impl Parser {
    // ==================== Statements ====================

    pub(crate) fn parse_block_until_end(&mut self) -> Result<Vec<Stmt>, ()> {
        let mut stmts = Vec::new();
        self.skip_newlines();
        while !self.depth_exceeded
            && !matches!(
                self.peek_kind(),
                TokenKind::KwEnd
                    | TokenKind::KwElse
                    | TokenKind::KwElsif
                    | TokenKind::KwWhen
                    | TokenKind::RBrace
                    | TokenKind::Eof
            )
            && !self.looks_like_attributed_when()
        {
            let before_pos = self.pos;
            match self.parse_stmt() {
                Ok(s) => stmts.push(s),
                Err(()) => {
                    if self.depth_exceeded {
                        return Err(());
                    }
                    self.sync_to_stmt_boundary();
                    if self.pos == before_pos
                        && !matches!(
                            self.peek_kind(),
                            TokenKind::KwEnd
                                | TokenKind::KwElse
                                | TokenKind::KwElsif
                                | TokenKind::KwWhen
                                | TokenKind::RBrace
                                | TokenKind::Eof
                        )
                    {
                        self.bump();
                    }
                }
            }
            self.skip_newlines();
        }
        if self.depth_exceeded {
            return Err(());
        }
        Ok(stmts)
    }

    pub(crate) fn parse_stmt(&mut self) -> Result<Stmt, ()> {
        if !self.enter_depth() {
            return Err(());
        }
        let res = self.parse_stmt_with_attrs();
        self.depth -= 1;
        res
    }

    pub(crate) fn parse_stmt_with_attrs(&mut self) -> Result<Stmt, ()> {
        let attrs = self.parse_attributes()?;
        let mut stmt = self.parse_stmt_inner()?;
        if !attrs.is_empty() {
            stmt.span = attrs[0].span.merge(stmt.span);
            stmt.attrs = attrs;
        }
        Ok(stmt)
    }

    pub(crate) fn parse_stmt_inner(&mut self) -> Result<Stmt, ()> {
        let start = self.peek().span;
        match self.peek_kind() {
            TokenKind::KwReturn => return self.parse_return_stmt(start),
            TokenKind::KwBreak => return self.parse_break_stmt(start),
            TokenKind::KwNext => return self.parse_next_stmt(start),
            TokenKind::KwWhile => return self.parse_while_stmt(start),
            TokenKind::KwFor => return self.parse_for_stmt(start),
            _ => {}
        }
        if self.at_ident("defer")
            && matches!(self.peek_at(1).kind, TokenKind::LBrace | TokenKind::KwDo)
        {
            return self.parse_defer_stmt(start);
        }
        if self.at_ident("proof")
            && matches!(self.peek_at(1).kind, TokenKind::LBrace | TokenKind::KwDo)
        {
            return self.parse_proof_stmt(start);
        }
        self.parse_expr_or_assign_stmt(start)
    }

    pub(crate) fn parse_return_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let value = if self.at_term()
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
            let e = self.parse_expr()?;
            Some(self.parse_command_call_if_applicable(e)?)
        };
        let guard = self.parse_opt_postfix_guard()?;
        let end = self.tokens[self.pos.saturating_sub(1)].span;
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Return { value, guard },
            span: start.merge(end),
        })
    }

    pub(crate) fn parse_break_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let guard = self.parse_opt_postfix_guard()?;
        let end = self.tokens[self.pos.saturating_sub(1)].span;
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Break { guard },
            span: start.merge(end),
        })
    }

    pub(crate) fn parse_next_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let guard = self.parse_opt_postfix_guard()?;
        let end = self.tokens[self.pos.saturating_sub(1)].span;
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Next { guard },
            span: start.merge(end),
        })
    }

    pub(crate) fn parse_while_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let if_cond = self.parse_if_cond()?;
        self.skip_newlines();
        let contracts = self.parse_contract_clauses()?;
        let body = self.parse_block_until_end()?;
        let end = self.expect(TokenKind::KwEnd, "`end` for while")?.span;
        let full_span = start.merge(end);
        match if_cond {
            IfCond::Expr(cond) => Ok(Stmt {
                attrs: Vec::new(),
                kind: StmtKind::While {
                    cond,
                    contracts,
                    body,
                },
                span: full_span,
            }),
            IfCond::Binding { pattern, value } => {
                // Desugar `while Some(x) = expr ... end` to:
                //   while true
                //     match expr
                //       when Some(x) => <body>
                //       when _       => break
                //     end
                //   end
                let match_expr = Expr {
                    kind: ExprKind::Match {
                        scrutinee: Box::new(value),
                        arms: vec![
                            MatchArm {
                                attrs: Vec::new(),
                                pattern,
                                body,
                                span: full_span,
                            },
                            MatchArm {
                                attrs: Vec::new(),
                                pattern: Pattern::Wildcard,
                                body: vec![Stmt {
                                    attrs: Vec::new(),
                                    kind: StmtKind::Break { guard: None },
                                    span: end,
                                }],
                                span: end,
                            },
                        ],
                    },
                    span: full_span,
                };
                Ok(Stmt {
                    attrs: Vec::new(),
                    kind: StmtKind::While {
                        cond: Expr {
                            kind: ExprKind::BoolLit(true),
                            span: start,
                        },
                        contracts,
                        body: vec![Stmt {
                            attrs: Vec::new(),
                            kind: StmtKind::Expr(match_expr),
                            span: full_span,
                        }],
                    },
                    span: full_span,
                })
            }
        }
    }

    pub(crate) fn parse_for_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let pattern = self.parse_for_pattern()?;
        self.expect(TokenKind::KwIn, "`in` in `for` loop")?;
        let iter = self.parse_expr()?;
        self.skip_newlines();
        let body = self.parse_block_until_end()?;
        let end = self.expect(TokenKind::KwEnd, "`end` for `for` loop")?.span;
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::For {
                pattern,
                iter,
                body,
            },
            span: start.merge(end),
        })
    }

    pub(crate) fn parse_defer_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let (body, end) = self.parse_braced_or_do_body()?;
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Defer(body),
            span: start.merge(end),
        })
    }

    pub(crate) fn parse_proof_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let (body, end) = self.parse_braced_or_do_body()?;
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Proof(body),
            span: start.merge(end),
        })
    }

    pub(crate) fn parse_expr_or_assign_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        // Struct field destructuring: `{ host, port } = cfg`, `{ host: h, port } = cfg`, `User { name, age } = u`
        if let Some((fields, target_span)) = self.try_parse_struct_destructure() {
            self.expect(TokenKind::Eq, "`=`")?;
            self.skip_only_newlines();
            let value = self.parse_expr()?;
            let span = target_span.merge(value.span);
            let stmt = Stmt {
                attrs: Vec::new(),
                kind: StmtKind::Assign {
                    target: AssignTarget::StructFields(fields),
                    op: AssignOp::Assign,
                    value,
                },
                span,
            };
            return self.maybe_wrap_postfix_guard(stmt);
        }

        // Helpful diagnostic for Rust/JS-style `let x = ...` or `var x = ...` local bindings
        if matches!(self.peek_kind(), TokenKind::Ident(k) if matches!(k.as_str(), "let" | "var"))
            && matches!(self.peek_at(1).kind, TokenKind::Ident(_))
            && matches!(self.peek_at(2).kind, TokenKind::Eq | TokenKind::Colon)
        {
            let kw = match self.peek_kind() {
                TokenKind::Ident(k) => k.clone(),
                _ => String::new(),
            };
            let var_name = match &self.peek_at(1).kind {
                TokenKind::Ident(s) => s.clone(),
                _ => String::new(),
            };
            let var_span = self.peek_at(1).span;
            let kw_span = self.peek().span;
            self.errors.push(
                Diagnostic::new(
                    format!("Demantoid does not use `{kw}` for local variables"),
                    kw_span,
                )
                .with_code("P0002")
                .with_label(format!("remove `{kw}` here"))
                .with_help(format!(
                    "declare local variables directly: `{var_name} = ...` or `{var_name}: Type = ...`"
                ))
                .with_fix_it(
                    Span::new(kw_span.start, var_span.start),
                    "",
                    format!("remove `{kw}`"),
                ),
            );
            return Err(());
        }

        // Decision B: accept `mut x: Type = expr` and `mut x = expr` as valid local bindings
        // while emitting an actionable `W0001` warning + 1-click `FixIt` to remove redundant `mut`.
        if matches!(self.peek_kind(), TokenKind::KwMut)
            && matches!(self.peek_at(1).kind, TokenKind::Ident(_))
            && matches!(self.peek_at(2).kind, TokenKind::Colon | TokenKind::Eq)
        {
            let mut_span = self.bump().span;
            let var_tok = self.peek().clone();
            let var_name = match &var_tok.kind {
                TokenKind::Ident(s) => s.clone(),
                _ => String::new(),
            };
            let is_typed = matches!(self.peek_at(1).kind, TokenKind::Colon);
            let example = if is_typed {
                format!("{var_name}: Type = ...")
            } else {
                format!("{var_name} = ...")
            };
            self.warnings.push(
                Diagnostic::warning("local variables do not need `mut`", mut_span)
                    .with_code("W0001")
                    .with_label("redundant `mut` on local variable")
                    .with_help(format!(
                        "local variables are mutable by default; write `{example}` (use `mut` only on function parameters or mut-borrows)"
                    ))
                    .with_fix_it(
                        Span::new(mut_span.start, var_tok.span.start),
                        "",
                        "remove redundant `mut`",
                    ),
            );
        }

        // Typed local binding: `name: Type = expr`
        if matches!(self.peek_kind(), TokenKind::Ident(_))
            && matches!(self.peek_at(1).kind, TokenKind::Colon)
        {
            let (name, _) = self.expect_ident("variable name")?;
            self.bump(); // `:`
            let ty = self.parse_type()?;
            self.expect(TokenKind::Eq, "`=`")?;
            self.skip_only_newlines();
            let raw_val = self.parse_expr()?;
            let value = self.parse_command_call_if_applicable(raw_val)?;
            let span = start.merge(value.span);
            let stmt = Stmt {
                attrs: Vec::new(),
                kind: StmtKind::TypedLet { name, ty, value },
                span,
            };
            return self.maybe_wrap_postfix_guard(stmt);
        }

        // Ruby-style command call with unary `-`, `[...]` array literal, or `(...)` grouped expr:
        // `puts -1`, `puts [1, 2]`, `assert (a == b).bitmask == 15_u64`
        // Must be recognized before `parse_expr()` so `puts -1` is not parsed as `puts - 1`,
        // `puts [1]` is not parsed as indexing `puts[1]`, and `assert (x).f == y` is not parsed as
        // `(assert(x)).f == y`.
        if let TokenKind::Ident(name) = self.peek_kind().clone() {
            if matches!(name.as_str(), "puts" | "print" | "eputs" | "assert")
                && matches!(
                    self.peek_at(1).kind,
                    TokenKind::Minus | TokenKind::LBracket | TokenKind::LParen
                )
                && self.peek().span.end < self.peek_at(1).span.start
            {
                let callee_tok = self.bump();
                let arg = self.parse_expr()?;
                let span = callee_tok.span.merge(arg.span);
                let expr = Expr {
                    kind: ExprKind::Call {
                        callee: Box::new(Expr {
                            kind: ExprKind::Ident(name),
                            span: callee_tok.span,
                        }),
                        type_args: Vec::new(),
                        args: vec![Arg {
                            name: None,
                            span: arg.span,
                            value: arg,
                        }],
                        block: None,
                    },
                    span,
                };
                let stmt = Stmt {
                    attrs: Vec::new(),
                    kind: StmtKind::Expr(expr),
                    span,
                };
                return self.maybe_wrap_postfix_guard(stmt);
            }
        }

        // Expression or assignment statement (including parallel multi-assign / swap)
        let mut expr = self.parse_expr()?;

        // Parallel multi-assign / tuple destructuring:
        // `a, b = expr`, `a, b = b, a`, `arr[i], arr[j] = arr[j], arr[i]`, `@x, @y = @y, @x`
        if matches!(self.peek_kind(), TokenKind::Comma) {
            let mut lhs_exprs = vec![expr];
            while matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                self.skip_only_newlines();
                lhs_exprs.push(self.parse_expr()?);
            }
            self.expect(TokenKind::Eq, "`=` in multi-assignment")?;
            self.skip_only_newlines();
            let first_rhs = self.parse_expr()?;
            let value = if matches!(self.peek_kind(), TokenKind::Comma) {
                let mut rhs_exprs = vec![first_rhs];
                while matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    self.skip_only_newlines();
                    rhs_exprs.push(self.parse_expr()?);
                }
                let rspan = rhs_exprs
                    .first()
                    .unwrap()
                    .span
                    .merge(rhs_exprs.last().unwrap().span);
                Expr {
                    kind: ExprKind::Tuple(rhs_exprs),
                    span: rspan,
                }
            } else {
                first_rhs
            };
            let span = start.merge(value.span);
            let all_idents = lhs_exprs
                .iter()
                .all(|e| matches!(e.kind, ExprKind::Ident(_)));
            let target = if all_idents {
                let names = lhs_exprs
                    .into_iter()
                    .map(|e| match e.kind {
                        ExprKind::Ident(s) => s,
                        _ => unreachable!(),
                    })
                    .collect();
                AssignTarget::Tuple(names)
            } else {
                AssignTarget::Multi(lhs_exprs)
            };
            let stmt = Stmt {
                attrs: Vec::new(),
                kind: StmtKind::Assign {
                    target,
                    op: AssignOp::Assign,
                    value,
                },
                span,
            };
            return self.maybe_wrap_postfix_guard(stmt);
        }

        // General Ruby-style parenless command calls at statement level:
        // e.g. `greet "Alice"`, `add 1, 2`, `obj.configure host: "localhost", port: 8080`,
        // `router.get "/hi" do |req| ... end`, `describe "Suite" do ... end`, `puts "Hello"`.
        expr = self.parse_command_call_if_applicable(expr)?;

        let assign_op = match self.peek_kind() {
            TokenKind::Eq => Some(AssignOp::Assign),
            TokenKind::PlusEq => Some(AssignOp::AddAssign),
            TokenKind::MinusEq => Some(AssignOp::SubAssign),
            TokenKind::StarEq => Some(AssignOp::MulAssign),
            TokenKind::SlashEq => Some(AssignOp::DivAssign),
            TokenKind::QuestionQEq => Some(AssignOp::CoalesceAssign),
            _ => None,
        };

        if let Some(op) = assign_op {
            self.bump();
            self.skip_only_newlines();
            let raw_val = self.parse_expr()?;
            let value = self.parse_command_call_if_applicable(raw_val)?;
            let span = start.merge(value.span);
            let target = if op == AssignOp::Assign {
                match expr.kind {
                    ExprKind::Tuple(lhs_exprs) if lhs_exprs.len() >= 2 => {
                        let all_idents = lhs_exprs
                            .iter()
                            .all(|e| matches!(e.kind, ExprKind::Ident(_)));
                        if all_idents {
                            let names = lhs_exprs
                                .into_iter()
                                .map(|e| match e.kind {
                                    ExprKind::Ident(s) => s,
                                    _ => unreachable!(),
                                })
                                .collect();
                            AssignTarget::Tuple(names)
                        } else {
                            AssignTarget::Multi(lhs_exprs)
                        }
                    }
                    _ => AssignTarget::Expr(expr),
                }
            } else {
                AssignTarget::Expr(expr)
            };
            let stmt = Stmt {
                attrs: Vec::new(),
                kind: StmtKind::Assign {
                    target,
                    op,
                    value,
                },
                span,
            };
            return self.maybe_wrap_postfix_guard(stmt);
        }

        let span = expr.span;
        let stmt = Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Expr(expr),
            span,
        };
        self.maybe_wrap_postfix_guard(stmt)
    }

    pub(crate) fn can_start_command_arg(&self) -> bool {
        match self.peek_kind() {
            TokenKind::StringLit(_)
            | TokenKind::StringStart(_)
            | TokenKind::IntLit(_)
            | TokenKind::FloatLit(_)
            | TokenKind::CharLit(_)
            | TokenKind::KwTrue
            | TokenKind::KwFalse
            | TokenKind::KwNil
            | TokenKind::FieldRef(_)
            | TokenKind::Colon
            | TokenKind::Bang
            | TokenKind::KwMut
            | TokenKind::KwTake
            | TokenKind::Pipe
            | TokenKind::PipePipe => true,
            TokenKind::Ident(s) => {
                !(s == "not" && matches!(self.peek_at(1).kind, TokenKind::KwIn))
            }
            TokenKind::LBrace => self.looks_like_map_literal(),
            _ => false,
        }
    }

    /// Parses general Ruby-style parenless function and method calls with 1+ arguments
    /// (positional, named `k: v`, `mut`/`take`, lambdas, plus optional trailing `do ... end` / `{ ... }`).
    pub(crate) fn parse_command_call_if_applicable(&mut self, expr: Expr) -> Result<Expr, ()> {
        let is_callable_head = matches!(
            &expr.kind,
            ExprKind::Ident(_) | ExprKind::FieldAccess { .. }
        ) || matches!(
            &expr.kind,
            ExprKind::Call {
                type_args,
                args,
                block: None,
                ..
            } if !type_args.is_empty() && args.is_empty()
        );
        if !is_callable_head || !self.can_start_command_arg() {
            return Ok(expr);
        }

        let prev_forbid = self.forbid_trailing_block;
        self.forbid_trailing_block = true;
        let mut args = Vec::new();
        let parse_res: Result<(), ()> = (|| {
            loop {
                let arg_start = self.peek().span;
                // Named argument `name: value` (only when identifier is followed by `:` and not `::`)
                if let Some(ident) = self.peek().as_ident_like().map(str::to_string) {
                    if matches!(self.peek_at(1).kind, TokenKind::Colon) {
                        self.bump(); // name
                        self.bump(); // `:`
                        let val = self.parse_expr()?;
                        let sp = arg_start.merge(val.span);
                        args.push(Arg {
                            name: Some(ident),
                            value: val,
                            span: sp,
                        });
                    } else {
                        let val = self.parse_expr()?;
                        let sp = val.span;
                        args.push(Arg {
                            name: None,
                            value: val,
                            span: sp,
                        });
                    }
                } else {
                    let val = self.parse_expr()?;
                    let sp = val.span;
                    args.push(Arg {
                        name: None,
                        value: val,
                        span: sp,
                    });
                }
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    self.skip_only_newlines();
                } else {
                    break;
                }
            }
            Ok(())
        })();
        self.forbid_trailing_block = prev_forbid;
        parse_res?;

        let block = self.parse_opt_trailing_block()?;
        let end_span = block
            .as_ref()
            .map(|b| b.span)
            .or_else(|| args.last().map(|a| a.span))
            .unwrap_or(expr.span);
        let span = expr.span.merge(end_span);

        let call_expr = match expr.kind {
            ExprKind::Call {
                callee,
                type_args,
                args: existing_args,
                block: None,
            } if !type_args.is_empty() && existing_args.is_empty() => Expr {
                kind: ExprKind::Call {
                    callee,
                    type_args,
                    args,
                    block,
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
                    args,
                    block,
                },
                span,
            },
        };
        Ok(call_expr)
    }

    pub(crate) fn try_parse_struct_destructure(&mut self) -> Option<(Vec<(String, String)>, Span)> {
        let saved = self.pos;
        let start = self.peek().span;
        // Optional uppercase struct type prefix: `User { name, age } = u`
        if let TokenKind::Ident(name) = self.peek_kind() {
            if name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && matches!(self.peek_at(1).kind, TokenKind::LBrace)
            {
                self.bump();
            } else {
                return None;
            }
        }
        if !matches!(self.peek_kind(), TokenKind::LBrace) {
            self.pos = saved;
            return None;
        }
        self.bump(); // `{`
        self.skip_only_newlines();
        let mut fields = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            let field = match self.peek_kind().clone() {
                TokenKind::Ident(s) => {
                    self.bump();
                    s
                }
                _ => {
                    self.pos = saved;
                    return None;
                }
            };
            let binding = if matches!(self.peek_kind(), TokenKind::Colon) {
                self.bump();
                match self.peek_kind().clone() {
                    TokenKind::Ident(s) => {
                        self.bump();
                        s
                    }
                    _ => {
                        self.pos = saved;
                        return None;
                    }
                }
            } else {
                field.clone()
            };
            fields.push((field, binding));
            self.skip_only_newlines();
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                self.skip_only_newlines();
            } else {
                break;
            }
        }
        if fields.is_empty() || !matches!(self.peek_kind(), TokenKind::RBrace) {
            self.pos = saved;
            return None;
        }
        let rbrace_span = self.bump().span;
        if !matches!(self.peek_kind(), TokenKind::Eq) {
            self.pos = saved;
            return None;
        }
        Some((fields, start.merge(rbrace_span)))
    }

    pub(crate) fn maybe_wrap_postfix_guard(&mut self, stmt: Stmt) -> Result<Stmt, ()> {
        let Some(guard) = self.parse_opt_postfix_guard()? else {
            return Ok(stmt);
        };
        let (cond_expr, guard_end) = match guard {
            PostfixGuard::If(c) => {
                let end = c.span;
                (c, end)
            }
            PostfixGuard::Unless(c) => {
                let end = c.span;
                let neg = Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(c),
                    },
                    span: end,
                };
                (neg, end)
            }
        };
        let span = stmt.span.merge(guard_end);
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Expr(Expr {
                kind: ExprKind::If {
                    cond: Box::new(IfCond::Expr(cond_expr)),
                    then_branch: vec![stmt],
                    elsifs: Vec::new(),
                    else_branch: None,
                },
                span,
            }),
            span,
        })
    }

    pub(crate) fn parse_for_pattern(&mut self) -> Result<Pattern, ()> {
        let first = self.parse_pattern()?;
        if matches!(self.peek_kind(), TokenKind::Comma) {
            let mut pats = vec![first];
            while matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                pats.push(self.parse_pattern()?);
            }
            Ok(Pattern::Tuple(pats))
        } else {
            Ok(first)
        }
    }

    pub(crate) fn parse_opt_postfix_guard(&mut self) -> Result<Option<PostfixGuard>, ()> {
        match self.peek_kind() {
            TokenKind::KwIf => {
                self.bump();
                Ok(Some(PostfixGuard::If(self.parse_expr()?)))
            }
            TokenKind::KwUnless => {
                self.bump();
                Ok(Some(PostfixGuard::Unless(self.parse_expr()?)))
            }
            _ => Ok(None),
        }
    }

    pub(crate) fn parse_braced_or_do_body(&mut self) -> Result<(Vec<Stmt>, Span), ()> {
        if matches!(self.peek_kind(), TokenKind::LBrace) {
            self.bump();
            let body = self.parse_block_until_end()?;
            let end = self.expect(TokenKind::RBrace, "`}`")?.span;
            Ok((body, end))
        } else {
            self.expect(TokenKind::KwDo, "`do`")?;
            let body = self.parse_block_until_end()?;
            let end = self.expect(TokenKind::KwEnd, "`end`")?.span;
            Ok((body, end))
        }
    }
}
