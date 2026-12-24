use demantoid_ast::*;
use demantoid_lexer::{Token, TokenKind};

const MAX_PARSE_DEPTH: usize = 64;

pub(crate) struct Parser {
    pub(crate) tokens: Vec<Token>,
    pub(crate) pos: usize,
    pub(crate) errors: Vec<Diagnostic>,
    pub(crate) depth: usize,
    pub(crate) depth_exceeded: bool,
    pub(crate) forbid_trailing_block: bool,
}

impl Parser {
    pub(crate) fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            errors: Vec::new(),
            depth: 0,
            depth_exceeded: false,
            forbid_trailing_block: false,
        }
    }

    #[inline]
    pub(crate) fn enter_depth(&mut self) -> bool {
        if self.depth >= MAX_PARSE_DEPTH {
            if !self.depth_exceeded {
                self.depth_exceeded = true;
                self.error_here(format!(
                    "maximum nesting depth ({MAX_PARSE_DEPTH}) exceeded"
                ));
            }
            return false;
        }
        self.depth += 1;
        true
    }

    pub(crate) fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    pub(crate) fn peek_at(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.pos + offset)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    pub(crate) fn peek_kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    pub(crate) fn at_eof(&self) -> bool {
        matches!(self.peek_kind(), TokenKind::Eof)
    }

    pub(crate) fn at_term(&self) -> bool {
        matches!(
            self.peek_kind(),
            TokenKind::Newline | TokenKind::Semi | TokenKind::Eof
        )
    }

    pub(crate) fn at_ident(&self, text: &str) -> bool {
        matches!(self.peek_kind(), TokenKind::Ident(s) if s == text)
    }

    pub(crate) fn bump(&mut self) -> Token {
        let tok = self.peek().clone();
        if !matches!(tok.kind, TokenKind::Eof) {
            self.pos += 1;
        }
        tok
    }

    pub(crate) fn skip_newlines(&mut self) {
        while matches!(self.peek_kind(), TokenKind::Newline | TokenKind::Semi) {
            self.pos += 1;
        }
    }

    pub(crate) fn skip_only_newlines(&mut self) {
        while matches!(self.peek_kind(), TokenKind::Newline) {
            self.pos += 1;
        }
    }

    pub(crate) fn expect(&mut self, expected: TokenKind, label: &str) -> Result<Token, ()> {
        if *self.peek_kind() == expected {
            Ok(self.bump())
        } else {
            self.error_here(format!("expected {label}, found {:?}", self.peek_kind()));
            Err(())
        }
    }

    pub(crate) fn expect_ident(&mut self, label: &str) -> Result<(String, Span), ()> {
        match self.peek().clone() {
            Token {
                kind: TokenKind::Ident(s),
                span,
            } => {
                self.pos += 1;
                Ok((s, span))
            }
            other => {
                self.error(
                    format!("expected {label}, found {:?}", other.kind),
                    other.span,
                );
                Err(())
            }
        }
    }

    pub(crate) fn expect_ident_like(&mut self, label: &str) -> Result<(String, Span), ()> {
        let tok = self.peek().clone();
        if let Some(name) = tok.as_ident_like() {
            let name = name.to_string();
            let span = tok.span;
            self.pos += 1;
            Ok((name, span))
        } else {
            self.error(format!("expected {label}, found {:?}", tok.kind), tok.span);
            Err(())
        }
    }

    pub(crate) fn expect_field_ref(&mut self) -> Result<(String, Span), ()> {
        match self.peek().clone() {
            Token {
                kind: TokenKind::FieldRef(s),
                span,
            } => {
                self.pos += 1;
                Ok((s, span))
            }
            other => {
                self.error(
                    format!("expected `@field`, found {:?}", other.kind),
                    other.span,
                );
                Err(())
            }
        }
    }

    pub(crate) fn error(&mut self, msg: impl Into<String>, span: Span) {
        self.errors.push(Diagnostic::new(msg, span));
    }

    pub(crate) fn error_here(&mut self, msg: impl Into<String>) {
        let span = self.peek().span;
        self.error(msg, span);
    }

    pub(crate) fn sync_to_newline(&mut self) {
        while !self.at_term() {
            self.pos += 1;
        }
        self.skip_newlines();
    }
}
