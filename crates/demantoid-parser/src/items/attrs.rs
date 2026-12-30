use demantoid_ast::*;
use demantoid_lexer::{Token, TokenKind};

use crate::parser::Parser;

impl Parser {
    pub(crate) fn parse_attributes(&mut self) -> Result<Vec<Attribute>, ()> {
        let mut attrs = Vec::new();
        while matches!(self.peek_kind(), TokenKind::HashBracket) {
            let start = self.bump().span;
            let (name, _) = self.expect_ident("attribute name")?;
            let mut args = Vec::new();
            let mut cfg = None;
            if name == "cfg" {
                self.expect(TokenKind::LParen, "`(` after `cfg`")?;
                self.skip_only_newlines();
                let pred = self.parse_cfg_predicate()?;
                self.skip_only_newlines();
                self.expect(TokenKind::RParen, "`)` after `cfg` predicate")?;
                cfg = Some(pred);
            } else if matches!(self.peek_kind(), TokenKind::LParen) {
                self.bump();
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    let arg = match self.peek_kind().clone() {
                        TokenKind::StringLit(s) => {
                            self.bump();
                            s
                        }
                        TokenKind::IntLit(n) => {
                            self.bump();
                            n
                        }
                        _ => {
                            let (ident, _) = self.expect_ident_like("attribute argument")?;
                            if matches!(self.peek_kind(), TokenKind::LParen) {
                                self.bump();
                                let mut nested = Vec::new();
                                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof)
                                {
                                    let sub = match self.peek_kind().clone() {
                                        TokenKind::StringLit(s) => {
                                            self.bump();
                                            s
                                        }
                                        TokenKind::IntLit(n) => {
                                            self.bump();
                                            n
                                        }
                                        _ => self.expect_ident_like("nested attribute arg")?.0,
                                    };
                                    nested.push(sub);
                                    if matches!(self.peek_kind(), TokenKind::Comma) {
                                        self.bump();
                                    } else {
                                        break;
                                    }
                                }
                                self.expect(TokenKind::RParen, "`)`")?;
                                format!("{ident}({})", nested.join(","))
                            } else if matches!(self.peek_kind(), TokenKind::Colon | TokenKind::Eq) {
                                self.bump();
                                if matches!(self.peek_kind(), TokenKind::Colon) {
                                    self.bump();
                                }
                                let val = match self.peek_kind().clone() {
                                    TokenKind::StringLit(s) => {
                                        self.bump();
                                        s
                                    }
                                    TokenKind::IntLit(n) => {
                                        self.bump();
                                        n
                                    }
                                    _ => self.expect_ident_like("attribute value")?.0,
                                };
                                format!("{ident}:{val}")
                            } else {
                                ident
                            }
                        }
                    };
                    args.push(arg);
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect(TokenKind::RParen, "`)`")?;
            }
            let end = self.expect(TokenKind::RBracket, "`]`")?.span;
            attrs.push(Attribute {
                name,
                args,
                cfg,
                span: start.merge(end),
            });
            self.skip_newlines();
        }
        Ok(attrs)
    }

    pub(crate) fn parse_cfg_predicate(&mut self) -> Result<CfgPredicate, ()> {
        if !self.enter_depth() {
            return Err(());
        }
        let res = self.parse_cfg_predicate_inner();
        self.depth -= 1;
        res
    }

    pub(crate) fn parse_cfg_predicate_inner(&mut self) -> Result<CfgPredicate, ()> {
        let (ident, ident_span) = self.expect_ident_like("cfg predicate")?;
        self.skip_only_newlines();
        if matches!(self.peek_kind(), TokenKind::LParen) {
            self.bump(); // `(`
            self.skip_only_newlines();
            let mut sub = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                sub.push(self.parse_cfg_predicate()?);
                self.skip_only_newlines();
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    self.skip_only_newlines();
                } else {
                    break;
                }
            }
            self.expect(TokenKind::RParen, "`)` in cfg predicate")?;
            match ident.as_str() {
                "all" => Ok(CfgPredicate::All(sub)),
                "any" => Ok(CfgPredicate::Any(sub)),
                "not" => {
                    if sub.len() != 1 {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "`not(...)` in `#[cfg(...)]` requires exactly 1 predicate, found {}",
                                    sub.len()
                                ),
                                ident_span,
                            )
                            .with_code("P0013")
                            .with_label("`not(...)` takes exactly one argument")
                            .with_help("example: `#[cfg(not(windows))]` or `#[cfg(not(any(unix, windows)))]`"),
                        );
                        return Err(());
                    }
                    Ok(CfgPredicate::Not(Box::new(sub.pop().unwrap())))
                }
                other => {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "unknown cfg combinator `{other}` (expected `all`, `any`, or `not`)"
                            ),
                            ident_span,
                        )
                        .with_code("P0013")
                        .with_label("unknown `#[cfg(...)]` combinator")
                        .with_help("use `all(...)`, `any(...)`, or `not(...)`"),
                    );
                    Err(())
                }
            }
        } else if matches!(self.peek_kind(), TokenKind::Eq) {
            self.bump(); // `=`
            self.skip_only_newlines();
            match self.peek().clone() {
                Token {
                    kind: TokenKind::StringLit(val),
                    ..
                } => {
                    self.bump();
                    Ok(CfgPredicate::KeyValue {
                        key: ident,
                        value: val,
                    })
                }
                other => {
                    let found = crate::parser::display_token(&other.kind);
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "expected string literal value in `#[cfg({ident} = ...)]`, found {found}"
                            ),
                            other.span,
                        )
                        .with_code("P0013")
                        .with_label("expected a quoted string value")
                        .with_help(format!("example: `#[cfg({ident} = \"linux\")]`")),
                    );
                    Err(())
                }
            }
        } else {
            Ok(CfgPredicate::Flag(ident))
        }
    }


    /// Scans forward past zero or more `#[...]` attributes (and intervening newlines/semis),
    /// returning the token index of the token immediately following them.
    pub(crate) fn skip_attrs_peek_index(&self) -> usize {
        let mut idx = self.pos;
        while matches!(self.tokens.get(idx).map(|t| &t.kind), Some(TokenKind::HashBracket)) {
            idx += 1;
            let mut depth = 1usize;
            while idx < self.tokens.len() && depth > 0 {
                match self.tokens[idx].kind {
                    TokenKind::LBracket | TokenKind::HashBracket => depth += 1,
                    TokenKind::RBracket => depth -= 1,
                    TokenKind::Eof => break,
                    _ => {}
                }
                idx += 1;
            }
            while matches!(
                self.tokens.get(idx).map(|t| &t.kind),
                Some(TokenKind::Newline | TokenKind::Semi)
            ) {
                idx += 1;
            }
        }
        idx
    }

    pub(crate) fn looks_like_attributed_fn_start(&self) -> bool {
        let idx = self.skip_attrs_peek_index();
        self.looks_like_fn_start_at(idx)
    }

    pub(crate) fn looks_like_attributed_when(&self) -> bool {
        if !matches!(self.peek_kind(), TokenKind::HashBracket) {
            return false;
        }
        let idx = self.skip_attrs_peek_index();
        matches!(self.tokens.get(idx).map(|t| &t.kind), Some(TokenKind::KwWhen))
    }
}
