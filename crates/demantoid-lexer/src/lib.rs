use demantoid_ast::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    // Structural
    Newline,
    Semi,
    Eof,

    // Identifiers & literals
    Ident(String),
    FieldRef(String), // @field
    IntLit(String),
    FloatLit(String),
    CharLit(char),
    StringLit(String),
    StringStart(String), // "prefix #{
    StringMid(String),   // } mid #{
    StringEnd(String),   // } suffix"

    // Keywords
    KwModule,
    KwEnd,
    KwDef,
    KwPub,
    KwStruct,
    KwEnum,
    KwTrait,
    KwImpl,
    KwFor,
    KwIn,
    KwConst,
    KwType,
    KwWhere,
    KwMut,
    KwTake,
    KwIf,
    KwElsif,
    KwElse,
    KwThen,
    KwUnless,
    KwWhile,
    KwMatch,
    KwCase,
    KwWhen,
    KwReturn,
    KwBreak,
    KwNext,
    KwYield,
    KwDo,
    KwTry,
    KwOr,
    KwTrue,
    KwFalse,
    KwNil,

    // Delimiters
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    HashBracket, // #[

    // Punctuation & operators
    Comma,
    Dot,
    DotDot,
    DotDotEq,     // ..=
    DotDotDot,
    Colon,
    ColonColon,
    Arrow,        // ->
    FatArrow,     // =>
    Implies,      // ==>
    AmpDot,       // &.
    QuestionDot,  // ?.
    QuestionQ,    // ??
    QuestionQEq,  // ??=
    Question,     // ?
    Eq,           // =
    EqEq,         // ==
    Bang,         // !
    BangEq,       // !=
    Lt,           // <
    Le,           // <=
    Gt,           // >
    Ge,           // >=
    Shl,          // <<
    Shr,          // >>
    Plus,         // +
    PlusEq,       // +=
    Minus,        // -
    MinusEq,      // -=
    Star,         // *
    StarEq,       // *=
    Slash,        // /
    SlashEq,      // /=
    Percent,      // %
    Amp,          // &
    AmpAmp,       // &&
    Pipe,         // |
    PipePipe,     // ||
    PipeGt,       // |>
    Caret,        // ^
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn as_ident_like(&self) -> Option<&str> {
        match &self.kind {
            TokenKind::Ident(s) => Some(s.as_str()),
            TokenKind::KwModule => Some("module"),
            TokenKind::KwEnd => Some("end"),
            TokenKind::KwDef => Some("def"),
            TokenKind::KwPub => Some("pub"),
            TokenKind::KwStruct => Some("struct"),
            TokenKind::KwEnum => Some("enum"),
            TokenKind::KwTrait => Some("trait"),
            TokenKind::KwImpl => Some("impl"),
            TokenKind::KwFor => Some("for"),
            TokenKind::KwIn => Some("in"),
            TokenKind::KwConst => Some("const"),
            TokenKind::KwType => Some("type"),
            TokenKind::KwWhere => Some("where"),
            TokenKind::KwMut => Some("mut"),
            TokenKind::KwTake => Some("take"),
            TokenKind::KwIf => Some("if"),
            TokenKind::KwElsif => Some("elsif"),
            TokenKind::KwElse => Some("else"),
            TokenKind::KwThen => Some("then"),
            TokenKind::KwUnless => Some("unless"),
            TokenKind::KwWhile => Some("while"),
            TokenKind::KwMatch => Some("match"),
            TokenKind::KwCase => Some("case"),
            TokenKind::KwWhen => Some("when"),
            TokenKind::KwReturn => Some("return"),
            TokenKind::KwBreak => Some("break"),
            TokenKind::KwNext => Some("next"),
            TokenKind::KwYield => Some("yield"),
            TokenKind::KwDo => Some("do"),
            TokenKind::KwTry => Some("try"),
            TokenKind::KwOr => Some("or"),
            TokenKind::KwTrue => Some("true"),
            TokenKind::KwFalse => Some("false"),
            TokenKind::KwNil => Some("nil"),
            _ => None,
        }
    }
}

pub fn tokenize(src: &str) -> Result<Vec<Token>, Vec<Diagnostic>> {
    Lexer::new(src).run()
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    interp_stack: Vec<usize>, // brace nesting depth per active `#{ ... }`
    errors: Vec<Diagnostic>,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            interp_stack: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.bytes.get(self.pos).copied()?;
        self.pos += 1;
        Some(b)
    }

    fn run(mut self) -> Result<Vec<Token>, Vec<Diagnostic>> {
        let mut tokens = Vec::new();

        while let Some(b) = self.peek() {
            match b {
                b' ' | b'\t' | b'\r' => {
                    self.pos += 1;
                }
                b'\n' => {
                    let start = self.pos;
                    self.pos += 1;
                    tokens.push(Token {
                        kind: TokenKind::Newline,
                        span: Span::new(start, self.pos),
                    });
                }
                b'#' => {
                    if self.peek_at(1) == Some(b'[') {
                        let start = self.pos;
                        self.pos += 2;
                        tokens.push(Token {
                            kind: TokenKind::HashBracket,
                            span: Span::new(start, self.pos),
                        });
                    } else {
                        while let Some(c) = self.peek() {
                            if c == b'\n' {
                                break;
                            }
                            self.pos += 1;
                        }
                    }
                }
                b'"' => {
                    let tok = self.lex_string(true);
                    tokens.push(tok);
                }
                b'\'' => {
                    let tok = self.lex_char();
                    tokens.push(tok);
                }
                b'@' => {
                    let start = self.pos;
                    self.pos += 1;
                    let name_start = self.pos;
                    while let Some(c) = self.peek() {
                        if c.is_ascii_alphanumeric() || c == b'_' {
                            self.pos += 1;
                        } else {
                            break;
                        }
                    }
                    if self.pos == name_start {
                        self.errors.push(Diagnostic::new(
                            "expected field name after `@`",
                            Span::new(start, self.pos),
                        ));
                    } else {
                        let name = self.src[name_start..self.pos].to_string();
                        tokens.push(Token {
                            kind: TokenKind::FieldRef(name),
                            span: Span::new(start, self.pos),
                        });
                    }
                }
                b'0'..=b'9' => {
                    tokens.push(self.lex_number());
                }
                b'r' if self.starts_raw_string().is_some() => {
                    let hashes = self.starts_raw_string().unwrap();
                    tokens.push(self.lex_raw_string(hashes));
                }
                c if c.is_ascii_alphabetic() || c == b'_' => {
                    tokens.push(self.lex_ident_or_kw());
                }
                b'{' => {
                    let start = self.pos;
                    self.pos += 1;
                    if let Some(depth) = self.interp_stack.last_mut() {
                        *depth += 1;
                    }
                    tokens.push(Token {
                        kind: TokenKind::LBrace,
                        span: Span::new(start, self.pos),
                    });
                }
                b'}' => {
                    if let Some(depth) = self.interp_stack.last_mut() {
                        if *depth == 0 {
                            self.interp_stack.pop();
                            let tok = self.lex_string(false);
                            tokens.push(tok);
                            continue;
                        } else {
                            *depth -= 1;
                        }
                    }
                    let start = self.pos;
                    self.pos += 1;
                    tokens.push(Token {
                        kind: TokenKind::RBrace,
                        span: Span::new(start, self.pos),
                    });
                }
                _ => {
                    if let Some(tok) = self.lex_punct() {
                        tokens.push(tok);
                    }
                }
            }
        }

        tokens.push(Token {
            kind: TokenKind::Eof,
            span: Span::new(self.pos, self.pos),
        });

        if self.errors.is_empty() {
            Ok(tokens)
        } else {
            Err(self.errors)
        }
    }

    fn lex_string(&mut self, opening: bool) -> Token {
        let start = self.pos;
        self.pos += 1; // consume opening `"` or closing `}` of interpolation
        let mut out = String::new();

        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            match b {
                b'"' => {
                    self.pos += 1;
                    let kind = if opening {
                        TokenKind::StringLit(out)
                    } else {
                        TokenKind::StringEnd(out)
                    };
                    return Token {
                        kind,
                        span: Span::new(start, self.pos),
                    };
                }
                b'#' if self.peek_at(1) == Some(b'{') => {
                    self.pos += 2;
                    self.interp_stack.push(0);
                    let kind = if opening {
                        TokenKind::StringStart(out)
                    } else {
                        TokenKind::StringMid(out)
                    };
                    return Token {
                        kind,
                        span: Span::new(start, self.pos),
                    };
                }
                b'\\' => {
                    self.pos += 1;
                    if let Some(esc) = self.bump() {
                        match esc {
                            b'n' => out.push('\n'),
                            b'r' => out.push('\r'),
                            b't' => out.push('\t'),
                            b'0' => out.push('\0'),
                            b'\\' => out.push('\\'),
                            b'"' => out.push('"'),
                            b'#' => out.push('#'),
                            b'x' => {
                                if let (Some(h1), Some(h2)) = (self.peek(), self.peek_at(1)) {
                                    if h1.is_ascii_hexdigit() && h2.is_ascii_hexdigit() {
                                        let hex = &self.src[self.pos..self.pos + 2];
                                        if let Ok(val) = u8::from_str_radix(hex, 16) {
                                            out.push(val as char);
                                            self.pos += 2;
                                        }
                                    }
                                }
                            }
                            other => {
                                out.push('\\');
                                out.push(other as char);
                            }
                        }
                    }
                }
                _ => {
                    let ch = self.src[self.pos..].chars().next().unwrap();
                    self.pos += ch.len_utf8();
                    out.push(ch);
                }
            }
        }

        self.errors.push(Diagnostic::new(
            "unterminated string literal",
            Span::new(start, self.pos),
        ));
        Token {
            kind: TokenKind::StringLit(out),
            span: Span::new(start, self.pos),
        }
    }

    fn starts_raw_string(&self) -> Option<usize> {
        if self.peek() != Some(b'r') {
            return None;
        }
        let mut hashes = 0usize;
        while self.peek_at(1 + hashes) == Some(b'#') {
            hashes += 1;
        }
        if self.peek_at(1 + hashes) == Some(b'"') {
            Some(hashes)
        } else {
            None
        }
    }

    fn lex_raw_string(&mut self, hashes: usize) -> Token {
        let start = self.pos;
        self.pos += 1 + hashes + 1; // consume `r`, `#`..., and opening `"`
        let content_start = self.pos;

        while self.pos < self.bytes.len() {
            if self.bytes[self.pos] == b'"' {
                let mut matched = true;
                for h in 0..hashes {
                    if self.peek_at(1 + h) != Some(b'#') {
                        matched = false;
                        break;
                    }
                }
                if matched {
                    let content = self.src[content_start..self.pos].to_string();
                    self.pos += 1 + hashes;
                    return Token {
                        kind: TokenKind::StringLit(content),
                        span: Span::new(start, self.pos),
                    };
                }
            }
            let ch = self.src[self.pos..].chars().next().unwrap();
            self.pos += ch.len_utf8();
        }

        let content = self.src[content_start..self.pos].to_string();
        self.errors.push(Diagnostic::new(
            "unterminated raw string literal",
            Span::new(start, self.pos),
        ));
        Token {
            kind: TokenKind::StringLit(content),
            span: Span::new(start, self.pos),
        }
    }

    fn lex_char(&mut self) -> Token {
        let start = self.pos;
        self.pos += 1; // opening `'`
        let ch = if self.peek() == Some(b'\\') {
            self.pos += 1;
            match self.bump() {
                Some(b'n') => '\n',
                Some(b'r') => '\r',
                Some(b't') => '\t',
                Some(b'0') => '\0',
                Some(b'\\') => '\\',
                Some(b'\'') => '\'',
                Some(c) => c as char,
                None => '\0',
            }
        } else if self.pos < self.bytes.len() {
            let c = self.src[self.pos..].chars().next().unwrap();
            self.pos += c.len_utf8();
            c
        } else {
            '\0'
        };

        if self.peek() == Some(b'\'') {
            self.pos += 1;
        } else {
            self.errors.push(Diagnostic::new(
                "unterminated character literal",
                Span::new(start, self.pos),
            ));
        }

        Token {
            kind: TokenKind::CharLit(ch),
            span: Span::new(start, self.pos),
        }
    }

    fn lex_number(&mut self) -> Token {
        let start = self.pos;
        if self.peek() == Some(b'0') && matches!(self.peek_at(1), Some(b'x' | b'X' | b'b' | b'B'))
        {
            self.pos += 2;
            while let Some(c) = self.peek() {
                if c.is_ascii_hexdigit() || c == b'_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            self.consume_num_suffix();
            return Token {
                kind: TokenKind::IntLit(self.src[start..self.pos].to_string()),
                span: Span::new(start, self.pos),
            };
        }

        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }

        let mut is_float = false;
        if self.peek() == Some(b'.') && self.peek_at(1).is_some_and(|c| c.is_ascii_digit()) {
            is_float = true;
            self.pos += 1;
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() || c == b'_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        self.consume_num_suffix();
        let text = self.src[start..self.pos].to_string();
        Token {
            kind: if is_float {
                TokenKind::FloatLit(text)
            } else {
                TokenKind::IntLit(text)
            },
            span: Span::new(start, self.pos),
        }
    }

    fn consume_num_suffix(&mut self) {
        if self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            while let Some(c) = self.peek() {
                if c.is_ascii_alphanumeric() || c == b'_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }
    }

    fn lex_ident_or_kw(&mut self) -> Token {
        let start = self.pos;
        let starts_lower = self.bytes[start].is_ascii_lowercase() || self.bytes[start] == b'_';
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }

        // Ruby-style predicate (`empty?`) or in-place mutation (`push!`) suffixes.
        // Only attach `?` to lowercase identifiers (so `Str?` lexes as `Ident("Str")`, `Question`)
        // and never steal `?.`, `??`, or `!=`.
        if starts_lower {
            match self.peek() {
                Some(b'?') if !matches!(self.peek_at(1), Some(b'.' | b'?')) => {
                    self.pos += 1;
                }
                Some(b'!') if self.peek_at(1) != Some(b'=') => {
                    self.pos += 1;
                }
                _ => {}
            }
        }

        let text = &self.src[start..self.pos];
        let kind = match text {
            "module" => TokenKind::KwModule,
            "end" => TokenKind::KwEnd,
            "def" => TokenKind::KwDef,
            "pub" => TokenKind::KwPub,
            "struct" => TokenKind::KwStruct,
            "enum" => TokenKind::KwEnum,
            "trait" => TokenKind::KwTrait,
            "impl" => TokenKind::KwImpl,
            "for" => TokenKind::KwFor,
            "in" => TokenKind::KwIn,
            "const" => TokenKind::KwConst,
            "type" => TokenKind::KwType,
            "where" => TokenKind::KwWhere,
            "mut" => TokenKind::KwMut,
            "take" => TokenKind::KwTake,
            "if" => TokenKind::KwIf,
            "elsif" => TokenKind::KwElsif,
            "else" => TokenKind::KwElse,
            "then" => TokenKind::KwThen,
            "unless" => TokenKind::KwUnless,
            "while" => TokenKind::KwWhile,
            "match" => TokenKind::KwMatch,
            "case" => TokenKind::KwCase,
            "when" => TokenKind::KwWhen,
            "return" => TokenKind::KwReturn,
            "break" => TokenKind::KwBreak,
            "next" => TokenKind::KwNext,
            "yield" => TokenKind::KwYield,
            "do" => TokenKind::KwDo,
            "try" => TokenKind::KwTry,
            "or" => TokenKind::KwOr,
            "true" => TokenKind::KwTrue,
            "false" => TokenKind::KwFalse,
            "nil" => TokenKind::KwNil,
            _ => TokenKind::Ident(text.to_string()),
        };

        Token {
            kind,
            span: Span::new(start, self.pos),
        }
    }

    fn lex_punct(&mut self) -> Option<Token> {
        let start = self.pos;
        let b0 = self.bytes[self.pos];
        let b1 = self.peek_at(1);
        let b2 = self.peek_at(2);

        let (kind, len) = match (b0, b1, b2) {
            (b'=', Some(b'='), Some(b'>')) => (TokenKind::Implies, 3),
            (b'.', Some(b'.'), Some(b'.')) => (TokenKind::DotDotDot, 3),
            (b'.', Some(b'.'), Some(b'=')) => (TokenKind::DotDotEq, 3),
            (b'?', Some(b'?'), Some(b'=')) => (TokenKind::QuestionQEq, 3),
            (b'-', Some(b'>'), _) => (TokenKind::Arrow, 2),
            (b'=', Some(b'>'), _) => (TokenKind::FatArrow, 2),
            (b':', Some(b':'), _) => (TokenKind::ColonColon, 2),
            (b'.', Some(b'.'), _) => (TokenKind::DotDot, 2),
            (b'=', Some(b'='), _) => (TokenKind::EqEq, 2),
            (b'!', Some(b'='), _) => (TokenKind::BangEq, 2),
            (b'<', Some(b'='), _) => (TokenKind::Le, 2),
            (b'>', Some(b'='), _) => (TokenKind::Ge, 2),
            (b'<', Some(b'<'), _) => (TokenKind::Shl, 2),
            (b'>', Some(b'>'), _) => (TokenKind::Shr, 2),
            (b'+', Some(b'='), _) => (TokenKind::PlusEq, 2),
            (b'-', Some(b'='), _) => (TokenKind::MinusEq, 2),
            (b'*', Some(b'='), _) => (TokenKind::StarEq, 2),
            (b'/', Some(b'='), _) => (TokenKind::SlashEq, 2),
            (b'&', Some(b'&'), _) => (TokenKind::AmpAmp, 2),
            (b'|', Some(b'|'), _) => (TokenKind::PipePipe, 2),
            (b'|', Some(b'>'), _) => (TokenKind::PipeGt, 2),
            (b'&', Some(b'.'), _) => (TokenKind::AmpDot, 2),
            (b'?', Some(b'.'), _) => (TokenKind::QuestionDot, 2),
            (b'?', Some(b'?'), _) => (TokenKind::QuestionQ, 2),
            (b'(', _, _) => (TokenKind::LParen, 1),
            (b')', _, _) => (TokenKind::RParen, 1),
            (b'[', _, _) => (TokenKind::LBracket, 1),
            (b']', _, _) => (TokenKind::RBracket, 1),
            (b';', _, _) => (TokenKind::Semi, 1),
            (b',', _, _) => (TokenKind::Comma, 1),
            (b'.', _, _) => (TokenKind::Dot, 1),
            (b':', _, _) => (TokenKind::Colon, 1),
            (b'?', _, _) => (TokenKind::Question, 1),
            (b'=', _, _) => (TokenKind::Eq, 1),
            (b'!', _, _) => (TokenKind::Bang, 1),
            (b'<', _, _) => (TokenKind::Lt, 1),
            (b'>', _, _) => (TokenKind::Gt, 1),
            (b'+', _, _) => (TokenKind::Plus, 1),
            (b'-', _, _) => (TokenKind::Minus, 1),
            (b'*', _, _) => (TokenKind::Star, 1),
            (b'/', _, _) => (TokenKind::Slash, 1),
            (b'%', _, _) => (TokenKind::Percent, 1),
            (b'&', _, _) => (TokenKind::Amp, 1),
            (b'|', _, _) => (TokenKind::Pipe, 1),
            (b'^', _, _) => (TokenKind::Caret, 1),
            _ => {
                let ch = self.src[self.pos..].chars().next().unwrap();
                self.pos += ch.len_utf8();
                self.errors.push(Diagnostic::new(
                    format!("unexpected character `{ch}`"),
                    Span::new(start, self.pos),
                ));
                return None;
            }
        };

        self.pos += len;
        Some(Token {
            kind,
            span: Span::new(start, self.pos),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<TokenKind> {
        tokenize(src)
            .expect("should tokenize")
            .into_iter()
            .map(|t| t.kind)
            .filter(|k| !matches!(k, TokenKind::Eof))
            .collect()
    }

    #[test]
    fn lexes_new_keywords_and_operators() {
        assert_eq!(
            kinds("case in yield |> => ??= ..= .. ... ==>"),
            vec![
                TokenKind::KwCase,
                TokenKind::KwIn,
                TokenKind::KwYield,
                TokenKind::PipeGt,
                TokenKind::FatArrow,
                TokenKind::QuestionQEq,
                TokenKind::DotDotEq,
                TokenKind::DotDot,
                TokenKind::DotDotDot,
                TokenKind::Implies,
            ]
        );
    }

    #[test]
    fn distinguishes_predicate_optional_coalesce_ternary_and_symbol() {
        assert_eq!(
            kinds("x.empty? ? :yes : :no"),
            vec![
                TokenKind::Ident("x".into()),
                TokenKind::Dot,
                TokenKind::Ident("empty?".into()),
                TokenKind::Question,
                TokenKind::Colon,
                TokenKind::Ident("yes".into()),
                TokenKind::Colon,
                TokenKind::Colon,
                TokenKind::Ident("no".into()),
            ]
        );
        assert_eq!(
            kinds("Str? port??=8080 x?.foo x??y"),
            vec![
                TokenKind::Ident("Str".into()),
                TokenKind::Question,
                TokenKind::Ident("port".into()),
                TokenKind::QuestionQEq,
                TokenKind::IntLit("8080".into()),
                TokenKind::Ident("x".into()),
                TokenKind::QuestionDot,
                TokenKind::Ident("foo".into()),
                TokenKind::Ident("x".into()),
                TokenKind::QuestionQ,
                TokenKind::Ident("y".into()),
            ]
        );
    }

    #[test]
    fn lexes_symbol_to_proc_with_predicate_and_bang_suffixes() {
        assert_eq!(
            kinds("users.select(&:active?).map(&:name).each(&:clear!)"),
            vec![
                TokenKind::Ident("users".into()),
                TokenKind::Dot,
                TokenKind::Ident("select".into()),
                TokenKind::LParen,
                TokenKind::Amp,
                TokenKind::Colon,
                TokenKind::Ident("active?".into()),
                TokenKind::RParen,
                TokenKind::Dot,
                TokenKind::Ident("map".into()),
                TokenKind::LParen,
                TokenKind::Amp,
                TokenKind::Colon,
                TokenKind::Ident("name".into()),
                TokenKind::RParen,
                TokenKind::Dot,
                TokenKind::Ident("each".into()),
                TokenKind::LParen,
                TokenKind::Amp,
                TokenKind::Colon,
                TokenKind::Ident("clear!".into()),
                TokenKind::RParen,
            ]
        );
    }

    #[test]
    fn contextual_words_stay_identifiers() {
        assert_eq!(
            kinds("with not"),
            vec![TokenKind::Ident("with".into()), TokenKind::Ident("not".into())]
        );
    }

    #[test]
    fn lexes_raw_strings_without_escapes_or_interpolation() {
        assert_eq!(
            kinds(r###"r"C:\Users\name\n#{x}" r#"say "hi" \t #{y}"# r##"inner "# end"##"###),
            vec![
                TokenKind::StringLit(r"C:\Users\name\n#{x}".into()),
                TokenKind::StringLit(r#"say "hi" \t #{y}"#.into()),
                TokenKind::StringLit(r##"inner "# end"##.into()),
            ]
        );
        // `r` followed by non-quote / non-`#"` remains an identifier
        assert_eq!(
            kinds("r = 1; r.foo; r#comment\nr_1"),
            vec![
                TokenKind::Ident("r".into()),
                TokenKind::Eq,
                TokenKind::IntLit("1".into()),
                TokenKind::Semi,
                TokenKind::Ident("r".into()),
                TokenKind::Dot,
                TokenKind::Ident("foo".into()),
                TokenKind::Semi,
                TokenKind::Ident("r".into()),
                TokenKind::Newline,
                TokenKind::Ident("r_1".into()),
            ]
        );
        // Unterminated raw string reports error
        assert!(tokenize(r#"r#"unterminated"#).is_err());
    }
}
