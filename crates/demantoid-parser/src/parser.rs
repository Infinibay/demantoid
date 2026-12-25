use demantoid_ast::*;
use demantoid_lexer::{Token, TokenKind};

const MAX_PARSE_DEPTH: usize = 64;

pub(crate) fn display_token(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Newline => "newline".to_string(),
        TokenKind::Semi => "`;`".to_string(),
        TokenKind::Eof => "end of file".to_string(),
        TokenKind::Ident(s) => format!("`{s}`"),
        TokenKind::FieldRef(s) => format!("`@{s}`"),
        TokenKind::IntLit(s) => format!("`{s}`"),
        TokenKind::FloatLit(s) => format!("`{s}`"),
        TokenKind::CharLit(c) => format!("`'{c}'`"),
        TokenKind::StringLit(_) => "string literal".to_string(),
        TokenKind::StringStart(_) => "interpolated string".to_string(),
        TokenKind::StringMid(_) | TokenKind::StringEnd(_) => "string interpolation".to_string(),
        TokenKind::KwModule => "`module`".to_string(),
        TokenKind::KwEnd => "`end`".to_string(),
        TokenKind::KwDef => "`def`".to_string(),
        TokenKind::KwPub => "`pub`".to_string(),
        TokenKind::KwStruct => "`struct`".to_string(),
        TokenKind::KwEnum => "`enum`".to_string(),
        TokenKind::KwTrait => "`trait`".to_string(),
        TokenKind::KwImpl => "`impl`".to_string(),
        TokenKind::KwFor => "`for`".to_string(),
        TokenKind::KwIn => "`in`".to_string(),
        TokenKind::KwConst => "`const`".to_string(),
        TokenKind::KwType => "`type`".to_string(),
        TokenKind::KwWhere => "`where`".to_string(),
        TokenKind::KwMut => "`mut`".to_string(),
        TokenKind::KwTake => "`take`".to_string(),
        TokenKind::KwIf => "`if`".to_string(),
        TokenKind::KwElsif => "`elsif`".to_string(),
        TokenKind::KwElse => "`else`".to_string(),
        TokenKind::KwThen => "`then`".to_string(),
        TokenKind::KwUnless => "`unless`".to_string(),
        TokenKind::KwWhile => "`while`".to_string(),
        TokenKind::KwMatch => "`match`".to_string(),
        TokenKind::KwCase => "`case`".to_string(),
        TokenKind::KwWhen => "`when`".to_string(),
        TokenKind::KwReturn => "`return`".to_string(),
        TokenKind::KwBreak => "`break`".to_string(),
        TokenKind::KwNext => "`next`".to_string(),
        TokenKind::KwYield => "`yield`".to_string(),
        TokenKind::KwDo => "`do`".to_string(),
        TokenKind::KwTry => "`try`".to_string(),
        TokenKind::KwOr => "`or`".to_string(),
        TokenKind::KwTrue => "`true`".to_string(),
        TokenKind::KwFalse => "`false`".to_string(),
        TokenKind::KwNil => "`nil`".to_string(),
        TokenKind::LParen => "`(`".to_string(),
        TokenKind::RParen => "`)`".to_string(),
        TokenKind::LBracket => "`[`".to_string(),
        TokenKind::RBracket => "`]`".to_string(),
        TokenKind::LBrace => "`{`".to_string(),
        TokenKind::RBrace => "`}`".to_string(),
        TokenKind::HashBracket => "`#[`".to_string(),
        TokenKind::Hash => "`#`".to_string(),
        TokenKind::Comma => "`,`".to_string(),
        TokenKind::Dot => "`.`".to_string(),
        TokenKind::DotDot => "`..`".to_string(),
        TokenKind::DotDotEq => "`..=`".to_string(),
        TokenKind::DotDotDot => "`...`".to_string(),
        TokenKind::Colon => "`:`".to_string(),
        TokenKind::ColonColon => "`::`".to_string(),
        TokenKind::Arrow => "`->`".to_string(),
        TokenKind::FatArrow => "`=>`".to_string(),
        TokenKind::Implies => "`==>`".to_string(),
        TokenKind::AmpDot => "`&.`".to_string(),
        TokenKind::QuestionDot => "`?.`".to_string(),
        TokenKind::QuestionQ => "`??`".to_string(),
        TokenKind::QuestionQEq => "`??=`".to_string(),
        TokenKind::Question => "`?`".to_string(),
        TokenKind::Eq => "`=`".to_string(),
        TokenKind::EqEq => "`==`".to_string(),
        TokenKind::Bang => "`!`".to_string(),
        TokenKind::BangEq => "`!=`".to_string(),
        TokenKind::Lt => "`<`".to_string(),
        TokenKind::Le => "`<=`".to_string(),
        TokenKind::Gt => "`>`".to_string(),
        TokenKind::Ge => "`>=`".to_string(),
        TokenKind::Shl => "`<<`".to_string(),
        TokenKind::Shr => "`>>`".to_string(),
        TokenKind::Plus => "`+`".to_string(),
        TokenKind::PlusEq => "`+=`".to_string(),
        TokenKind::Minus => "`-`".to_string(),
        TokenKind::MinusEq => "`-=`".to_string(),
        TokenKind::Star => "`*`".to_string(),
        TokenKind::StarEq => "`*=`".to_string(),
        TokenKind::Slash => "`/`".to_string(),
        TokenKind::SlashEq => "`/=`".to_string(),
        TokenKind::Percent => "`%`".to_string(),
        TokenKind::Amp => "`&`".to_string(),
        TokenKind::AmpAmp => "`&&`".to_string(),
        TokenKind::Pipe => "`|`".to_string(),
        TokenKind::PipePipe => "`||`".to_string(),
        TokenKind::PipeGt => "`|>`".to_string(),
        TokenKind::Caret => "`^`".to_string(),
    }
}

pub(crate) struct Parser {
    pub(crate) tokens: Vec<Token>,
    pub(crate) pos: usize,
    pub(crate) errors: Vec<Diagnostic>,
    pub(crate) warnings: Vec<Diagnostic>,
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
            warnings: Vec::new(),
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
                let span = self.peek().span;
                self.errors.push(
                    Diagnostic::new(
                        format!("maximum nesting depth ({MAX_PARSE_DEPTH}) exceeded"),
                        span,
                    )
                    .with_code("P0019")
                    .with_label("nesting limit reached here")
                    .with_help("simplify deeply nested expressions or split them into helper functions"),
                );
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
            let found = display_token(self.peek_kind());
            let span = self.peek().span;
            let diag = match expected {
                TokenKind::KwEnd => Diagnostic::new(
                    format!("expected {label}, found {found}"),
                    span,
                )
                .with_code("P0004")
                .with_label(format!("expected {label} here"))
                .with_help(
                    "every `def`, `if`, `while`, `for`, `match`, `struct`, `trait`, `impl`, `extend`, `extern_spec`, and `do` block must be closed with `end`",
                ),
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => Diagnostic::new(
                    format!("expected {label}, found {found}"),
                    span,
                )
                .with_code("P0005")
                .with_label(format!("expected closing {label} here"))
                .with_help(format!("check for a missing {label} or an extra token before it")),
                _ => Diagnostic::new(format!("expected {label}, found {found}"), span)
                    .with_code("P0006")
                    .with_label(format!("expected {label} here")),
            };
            self.errors.push(diag);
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
                let found = display_token(&other.kind);
                self.errors.push(
                    Diagnostic::new(format!("expected {label}, found {found}"), other.span)
                        .with_code("P0006")
                        .with_label(format!("expected {label} here")),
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
            let found = display_token(&tok.kind);
            self.errors.push(
                Diagnostic::new(format!("expected {label}, found {found}"), tok.span)
                    .with_code("P0006")
                    .with_label(format!("expected {label} here")),
            );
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
                let found = display_token(&other.kind);
                self.errors.push(
                    Diagnostic::new(format!("expected `@field`, found {found}"), other.span)
                        .with_code("P0006")
                        .with_label("expected a struct field reference like `@name`")
                        .with_help("prefix struct field references with `@` (e.g. `@count`)"),
                );
                Err(())
            }
        }
    }

    pub(crate) fn sync_to_newline(&mut self) {
        while !self.at_term() {
            self.pos += 1;
        }
        self.skip_newlines();
    }

    pub(crate) fn sync_to_stmt_boundary(&mut self) {
        while !self.at_term()
            && !matches!(
                self.peek_kind(),
                TokenKind::KwEnd
                    | TokenKind::KwElse
                    | TokenKind::KwElsif
                    | TokenKind::KwWhen
                    | TokenKind::RBrace
            )
        {
            self.pos += 1;
        }
    }
}
