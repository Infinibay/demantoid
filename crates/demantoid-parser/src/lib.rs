use demantoid_ast::*;
use demantoid_lexer::{tokenize, Token, TokenKind};

pub fn parse_str(src: &str) -> Result<Program, Vec<Diagnostic>> {
    let tokens = tokenize(src)?;
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program();
    if parser.errors.is_empty() {
        Ok(program)
    } else {
        Err(parser.errors)
    }
}

const MAX_PARSE_DEPTH: usize = 64;

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    errors: Vec<Diagnostic>,
    depth: usize,
    depth_exceeded: bool,
    forbid_trailing_block: bool,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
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
    fn enter_depth(&mut self) -> bool {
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

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn peek_at(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.pos + offset)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    fn at_eof(&self) -> bool {
        matches!(self.peek_kind(), TokenKind::Eof)
    }

    fn at_term(&self) -> bool {
        matches!(
            self.peek_kind(),
            TokenKind::Newline | TokenKind::Semi | TokenKind::Eof
        )
    }

    fn at_ident(&self, text: &str) -> bool {
        matches!(self.peek_kind(), TokenKind::Ident(s) if s == text)
    }

    fn bump(&mut self) -> Token {
        let tok = self.peek().clone();
        if !matches!(tok.kind, TokenKind::Eof) {
            self.pos += 1;
        }
        tok
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek_kind(), TokenKind::Newline | TokenKind::Semi) {
            self.pos += 1;
        }
    }

    fn skip_only_newlines(&mut self) {
        while matches!(self.peek_kind(), TokenKind::Newline) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, expected: TokenKind, label: &str) -> Result<Token, ()> {
        if *self.peek_kind() == expected {
            Ok(self.bump())
        } else {
            self.error_here(format!("expected {label}, found {:?}", self.peek_kind()));
            Err(())
        }
    }

    fn expect_ident(&mut self, label: &str) -> Result<(String, Span), ()> {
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

    fn expect_ident_like(&mut self, label: &str) -> Result<(String, Span), ()> {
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

    fn expect_field_ref(&mut self) -> Result<(String, Span), ()> {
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

    fn error(&mut self, msg: impl Into<String>, span: Span) {
        self.errors.push(Diagnostic::new(msg, span));
    }

    fn error_here(&mut self, msg: impl Into<String>) {
        let span = self.peek().span;
        self.error(msg, span);
    }

    fn sync_to_newline(&mut self) {
        while !self.at_term() {
            self.pos += 1;
        }
        self.skip_newlines();
    }

    // ==================== Program & Top-Level ====================

    fn parse_program(&mut self) -> Program {
        self.skip_newlines();
        let mut module = None;
        if matches!(self.peek_kind(), TokenKind::KwModule) {
            self.bump();
            if let Ok((name, _)) = self.expect_ident("module name") {
                module = Some(name);
            }
            self.skip_newlines();
        }

        let mut directives = Vec::new();
        let mut items = Vec::new();
        let mut top_level_specs: Vec<Stmt> = Vec::new();

        while !self.at_eof() && !self.depth_exceeded {
            self.skip_newlines();
            if self.at_eof() || self.depth_exceeded {
                break;
            }
            let Ok(attrs) = self.parse_attributes() else {
                if self.depth_exceeded {
                    break;
                }
                self.sync_to_newline();
                self.skip_newlines();
                continue;
            };
            if self.at_ident("no_alloc") || self.at_ident("using") || self.at_ident("import") {
                if let Ok(d) = self.parse_directive(attrs) {
                    directives.push(d);
                } else {
                    if self.depth_exceeded {
                        break;
                    }
                    self.sync_to_newline();
                }
            } else if self.looks_like_top_level_spec() {
                if let Ok(mut stmt) = self.parse_stmt() {
                    stmt.attrs = attrs;
                    top_level_specs.push(stmt);
                } else {
                    if self.depth_exceeded {
                        break;
                    }
                    self.sync_to_newline();
                }
            } else if let Ok(item) = self.parse_item_with_attrs(attrs) {
                items.push(item);
            } else {
                if self.depth_exceeded {
                    break;
                }
                self.sync_to_newline();
            }
            self.skip_newlines();
        }

        if !top_level_specs.is_empty() {
            let has_main = items.iter().any(|it| {
                matches!(&it.kind, ItemKind::Fn(f) if f.name == "main")
            });
            if has_main {
                let sp = top_level_specs[0].span;
                self.error(
                    "cannot mix top-level `describe` spec blocks with an explicit `def main`",
                    sp,
                );
            } else {
                let first_span = top_level_specs.first().unwrap().span;
                let last_span = top_level_specs.last().unwrap().span;
                let span = first_span.merge(last_span);
                let mut body = top_level_specs;
                body.push(Stmt {
                    attrs: Vec::new(),
                    kind: StmtKind::Expr(Expr {
                        kind: ExprKind::IntLit("0".to_string()),
                        span: last_span,
                    }),
                    span: last_span,
                });
                items.push(Item {
                    attrs: Vec::new(),
                    kind: ItemKind::Fn(FnDecl {
                        attrs: Vec::new(),
                        modifiers: FnModifiers::default(),
                        name: "main".to_string(),
                        generics: Vec::new(),
                        params: Vec::new(),
                        ret: Some(ReturnSpec {
                            binding: None,
                            ty: TypeExpr {
                                kind: TypeKind::Named {
                                    path: vec!["Int64".to_string()],
                                    args: Vec::new(),
                                },
                                span,
                            },
                        }),
                        extern_alias: None,
                        contracts: Vec::new(),
                        body: Some(FnBody::Block(body)),
                        span,
                    }),
                    span,
                });
            }
        }

        Program {
            module,
            directives,
            items,
        }
    }

    fn looks_like_top_level_spec(&self) -> bool {
        if let TokenKind::Ident(s) = self.peek_kind() {
            if matches!(s.as_str(), "describe" | "context" | "run_specs!") {
                return matches!(
                    self.peek_at(1).kind,
                    TokenKind::StringLit(_)
                        | TokenKind::StringStart(_)
                        | TokenKind::LParen
                        | TokenKind::KwDo
                );
            }
        }
        false
    }

    fn parse_directive(&mut self, attrs: Vec<Attribute>) -> Result<Directive, ()> {
        let attr_start = attrs.first().map(|a| a.span);
        if self.at_ident("no_alloc") {
            let tok = self.bump();
            let span = attr_start.map_or(tok.span, |s| s.merge(tok.span));
            return Ok(Directive::NoAlloc { attrs, span });
        }
        if self.at_ident("using") {
            let start = attr_start.unwrap_or_else(|| self.peek().span);
            self.bump();
            let (first, mut end) = self.expect_ident("module path after `using`")?;
            let mut path = vec![first];
            while matches!(self.peek_kind(), TokenKind::ColonColon | TokenKind::Dot) {
                self.bump();
                let (seg, sp) = self.expect_ident("path segment")?;
                path.push(seg);
                end = sp;
            }
            return Ok(Directive::Using {
                attrs,
                path,
                span: start.merge(end),
            });
        }
        if self.at_ident("import") {
            let start = attr_start.unwrap_or_else(|| self.peek().span);
            self.bump();
            let (first, mut end) = self.expect_ident("module path after `import`")?;
            let mut path = vec![first];
            while matches!(self.peek_kind(), TokenKind::ColonColon | TokenKind::Dot) {
                self.bump();
                let (seg, sp) = self.expect_ident_like("path segment")?;
                path.push(seg);
                end = sp;
            }
            let alias = if self.at_ident("as") {
                self.bump();
                let (al, sp) = self.expect_ident("alias after `as`")?;
                end = sp;
                Some(al)
            } else {
                None
            };
            return Ok(Directive::Import {
                attrs,
                path,
                alias,
                span: start.merge(end),
            });
        }
        self.error_here("expected directive");
        Err(())
    }

    fn parse_attributes(&mut self) -> Result<Vec<Attribute>, ()> {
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

    fn parse_cfg_predicate(&mut self) -> Result<CfgPredicate, ()> {
        if !self.enter_depth() {
            return Err(());
        }
        let res = self.parse_cfg_predicate_inner();
        self.depth -= 1;
        res
    }

    fn parse_cfg_predicate_inner(&mut self) -> Result<CfgPredicate, ()> {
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
                        self.error(
                            format!(
                                "`not(...)` in `#[cfg(...)]` requires exactly 1 predicate, found {}",
                                sub.len()
                            ),
                            ident_span,
                        );
                        return Err(());
                    }
                    Ok(CfgPredicate::Not(Box::new(sub.pop().unwrap())))
                }
                other => {
                    self.error(
                        format!(
                            "unknown cfg combinator `{other}` (expected `all`, `any`, or `not`)"
                        ),
                        ident_span,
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
                    self.error(
                        format!(
                            "expected string literal value in `#[cfg({ident} = ...)]`, found {:?}",
                            other.kind
                        ),
                        other.span,
                    );
                    Err(())
                }
            }
        } else {
            Ok(CfgPredicate::Flag(ident))
        }
    }

    fn parse_item_with_attrs(&mut self, attrs: Vec<Attribute>) -> Result<Item, ()> {
        let start = attrs
            .first()
            .map(|a| a.span)
            .unwrap_or_else(|| self.peek().span);

        let kind = match self.peek_kind() {
            TokenKind::KwModule => ItemKind::Module(self.parse_module_block()?),
            TokenKind::KwConst => ItemKind::Const(self.parse_const(false)?),
            TokenKind::KwType => ItemKind::TypeAlias(self.parse_type_alias(false)?),
            TokenKind::KwStruct => ItemKind::Struct(self.parse_struct(false, false)?),
            TokenKind::KwEnum => ItemKind::Enum(self.parse_enum(false)?),
            TokenKind::KwTrait => ItemKind::Trait(self.parse_trait(false)?),
            TokenKind::KwImpl => ItemKind::Impl(self.parse_impl()?),
            TokenKind::Ident(s) if s == "extend" => ItemKind::Extend(self.parse_extend()?),
            TokenKind::Ident(s) if s == "extern_spec" => {
                ItemKind::ExternSpec(self.parse_extern_spec()?)
            }
            TokenKind::Ident(s) if s == "factory" => ItemKind::Factory(self.parse_factory(false)?),
            TokenKind::Ident(s) if s == "view" && matches!(self.peek_at(1).kind, TokenKind::KwStruct) => {
                self.bump();
                ItemKind::Struct(self.parse_struct(false, true)?)
            }
            TokenKind::KwPub => {
                match &self.peek_at(1).kind {
                    TokenKind::KwConst => {
                        self.bump();
                        ItemKind::Const(self.parse_const(true)?)
                    }
                    TokenKind::KwType => {
                        self.bump();
                        ItemKind::TypeAlias(self.parse_type_alias(true)?)
                    }
                    TokenKind::KwStruct => {
                        self.bump();
                        ItemKind::Struct(self.parse_struct(true, false)?)
                    }
                    TokenKind::Ident(s)
                        if s == "view" && matches!(self.peek_at(2).kind, TokenKind::KwStruct) =>
                    {
                        self.bump();
                        self.bump();
                        ItemKind::Struct(self.parse_struct(true, true)?)
                    }
                    TokenKind::KwEnum => {
                        self.bump();
                        ItemKind::Enum(self.parse_enum(true)?)
                    }
                    TokenKind::KwTrait => {
                        self.bump();
                        ItemKind::Trait(self.parse_trait(true)?)
                    }
                    TokenKind::Ident(s) if s == "factory" => {
                        self.bump();
                        ItemKind::Factory(self.parse_factory(true)?)
                    }
                    _ => ItemKind::Fn(self.parse_fn(false)?),
                }
            }
            _ if self.looks_like_fn_start() => ItemKind::Fn(self.parse_fn(false)?),
            _ => {
                self.error_here(format!(
                    "expected top-level declaration, found {:?}",
                    self.peek_kind()
                ));
                return Err(());
            }
        };

        let end = self.tokens[self.pos.saturating_sub(1)].span;
        Ok(Item {
            attrs,
            kind,
            span: start.merge(end),
        })
    }

    fn looks_like_fn_start_at(&self, idx: usize) -> bool {
        let tok = self
            .tokens
            .get(idx)
            .unwrap_or_else(|| self.tokens.last().unwrap());
        match &tok.kind {
            TokenKind::KwDef | TokenKind::KwPub => true,
            TokenKind::Ident(s)
                if matches!(
                    s.as_str(),
                    "verified" | "total" | "pure" | "spec" | "view" | "trusted" | "gpu" | "kernel"
                ) =>
            {
                true
            }
            _ => false,
        }
    }

    fn looks_like_fn_start(&self) -> bool {
        self.looks_like_fn_start_at(self.pos)
    }

    /// Scans forward past zero or more `#[...]` attributes (and intervening newlines/semis),
    /// returning the token index of the token immediately following them.
    fn skip_attrs_peek_index(&self) -> usize {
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

    fn looks_like_attributed_fn_start(&self) -> bool {
        let idx = self.skip_attrs_peek_index();
        self.looks_like_fn_start_at(idx)
    }

    fn looks_like_attributed_when(&self) -> bool {
        if !matches!(self.peek_kind(), TokenKind::HashBracket) {
            return false;
        }
        let idx = self.skip_attrs_peek_index();
        matches!(self.tokens.get(idx).map(|t| &t.kind), Some(TokenKind::KwWhen))
    }

    fn parse_module_block(&mut self) -> Result<ModuleBlock, ()> {
        self.expect(TokenKind::KwModule, "`module`")?;
        let (name, _) = self.expect_ident("module name")?;
        self.skip_newlines();
        let mut directives = Vec::new();
        let mut items = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
            let attrs = self.parse_attributes()?;
            if self.at_ident("no_alloc") || self.at_ident("using") || self.at_ident("import") {
                directives.push(self.parse_directive(attrs)?);
            } else {
                items.push(self.parse_item_with_attrs(attrs)?);
            }
            self.skip_newlines();
        }
        self.expect(TokenKind::KwEnd, "`end` for module")?;
        Ok(ModuleBlock {
            name,
            directives,
            items,
        })
    }

    fn parse_const(&mut self, is_pub: bool) -> Result<ConstDecl, ()> {
        self.expect(TokenKind::KwConst, "`const`")?;
        let (name, _) = self.expect_ident("constant name")?;
        self.expect(TokenKind::Colon, "`:`")?;
        let ty = self.parse_type()?;
        self.expect(TokenKind::Eq, "`=`")?;
        self.skip_only_newlines();
        let value = self.parse_expr()?;
        Ok(ConstDecl {
            is_pub,
            name,
            ty,
            value,
        })
    }

    fn parse_type_alias(&mut self, is_pub: bool) -> Result<TypeAliasDecl, ()> {
        self.expect(TokenKind::KwType, "`type`")?;
        let (name, _) = self.expect_ident("type name")?;
        let generics = self.parse_opt_generic_params()?;
        self.expect(TokenKind::Eq, "`=`")?;
        let target = self.parse_type()?;
        let refinement = if matches!(self.peek_kind(), TokenKind::KwWhere) {
            self.bump();
            Some(self.parse_expr()?)
        } else {
            None
        };
        Ok(TypeAliasDecl {
            is_pub,
            name,
            generics,
            target,
            refinement,
        })
    }

    fn parse_struct(&mut self, is_pub: bool, is_view: bool) -> Result<StructDecl, ()> {
        self.expect(TokenKind::KwStruct, "`struct`")?;
        let (name, _) = self.expect_ident("struct name")?;
        let generics = self.parse_opt_generic_params()?;
        self.skip_newlines();

        let mut fields = Vec::new();
        let mut invariants = Vec::new();

        while !matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
            let fattrs = self.parse_attributes()?;
            if fattrs.is_empty()
                && self.at_ident("invariant")
                && !matches!(self.peek_at(1).kind, TokenKind::Colon)
            {
                self.bump();
                invariants.push(self.parse_expr()?);
            } else {
                let (fname, fstart) = self.expect_ident("field name")?;
                self.expect(TokenKind::Colon, "`:`")?;
                let ty = self.parse_type()?;
                let span = fattrs
                    .first()
                    .map_or(fstart, |a| a.span)
                    .merge(ty.span);
                fields.push(FieldDecl {
                    attrs: fattrs,
                    name: fname,
                    ty,
                    span,
                });
            }
            self.skip_newlines();
        }
        self.expect(TokenKind::KwEnd, "`end` for struct")?;

        Ok(StructDecl {
            is_pub,
            is_view,
            name,
            generics,
            fields,
            invariants,
        })
    }

    fn parse_enum(&mut self, is_pub: bool) -> Result<EnumDecl, ()> {
        self.expect(TokenKind::KwEnum, "`enum`")?;
        let (name, _) = self.expect_ident("enum name")?;
        let generics = self.parse_opt_generic_params()?;
        self.expect(TokenKind::Eq, "`=`")?;
        self.skip_only_newlines();

        let mut variants = Vec::new();
        loop {
            let vattrs = self.parse_attributes()?;
            let (vname, vstart) = self.expect_ident("enum variant name")?;
            let mut fields = Vec::new();
            let mut vend = vstart;
            if matches!(self.peek_kind(), TokenKind::LParen) {
                self.bump();
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    fields.push(self.parse_type()?);
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                vend = self.expect(TokenKind::RParen, "`)`")?.span;
            }
            let span = vattrs.first().map_or(vstart, |a| a.span).merge(vend);
            variants.push(EnumVariant {
                attrs: vattrs,
                name: vname,
                fields,
                span,
            });
            if matches!(self.peek_kind(), TokenKind::Pipe) {
                self.bump();
                self.skip_only_newlines();
            } else {
                break;
            }
        }

        Ok(EnumDecl {
            is_pub,
            name,
            generics,
            variants,
        })
    }

    fn parse_trait(&mut self, is_pub: bool) -> Result<TraitDecl, ()> {
        self.expect(TokenKind::KwTrait, "`trait`")?;
        let (name, _) = self.expect_ident("trait name")?;
        let generics = self.parse_opt_generic_params()?;

        if matches!(self.peek_kind(), TokenKind::Eq) {
            self.bump();
            let alias_target = self.parse_type()?;
            return Ok(TraitDecl {
                is_pub,
                name,
                generics,
                alias_target: Some(alias_target),
                methods: Vec::new(),
            });
        }

        self.skip_newlines();
        let mut methods = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
            let mattrs = self.parse_attributes()?;
            methods.push(self.parse_fn_with_attrs(true, mattrs)?);
            self.skip_newlines();
        }
        self.expect(TokenKind::KwEnd, "`end` for trait")?;

        Ok(TraitDecl {
            is_pub,
            name,
            generics,
            alias_target: None,
            methods,
        })
    }

    fn parse_impl(&mut self) -> Result<ImplDecl, ()> {
        self.expect(TokenKind::KwImpl, "`impl`")?;
        let generics = self.parse_opt_generic_params()?;
        let first_ty = self.parse_type()?;

        let (trait_ty, target_ty) = if matches!(self.peek_kind(), TokenKind::KwFor) {
            self.bump();
            let target = self.parse_type()?;
            (Some(first_ty), target)
        } else {
            (None, first_ty)
        };

        if self.at_ident("via") {
            self.bump();
            let via = if self.at_ident("variants") {
                self.bump();
                ImplVia::Variants
            } else {
                let (field, _) = self.expect_field_ref()?;
                ImplVia::Field(field)
            };
            return Ok(ImplDecl {
                generics,
                trait_ty,
                target_ty,
                via: Some(via),
                delegates: Vec::new(),
                methods: Vec::new(),
            });
        }

        self.skip_newlines();
        let mut delegates = Vec::new();
        let mut methods = Vec::new();

        while !matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
            let mattrs = self.parse_attributes()?;
            if self.at_ident("delegate") {
                delegates.push(self.parse_delegate(mattrs)?);
            } else {
                methods.push(self.parse_fn_with_attrs(false, mattrs)?);
            }
            self.skip_newlines();
        }
        self.expect(TokenKind::KwEnd, "`end` for impl")?;

        Ok(ImplDecl {
            generics,
            trait_ty,
            target_ty,
            via: None,
            delegates,
            methods,
        })
    }

    fn parse_delegate(&mut self, attrs: Vec<Attribute>) -> Result<DelegateDecl, ()> {
        let start = attrs
            .first()
            .map(|a| a.span)
            .unwrap_or_else(|| self.peek().span);
        self.bump(); // `delegate`
        let mut methods = Vec::new();
        loop {
            self.expect(TokenKind::Colon, "`:` before delegated method symbol")?;
            let (sym, _) = self.expect_ident_like("delegated method name")?;
            methods.push(sym);
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        if !self.at_ident("to") {
            self.error_here("expected `to:` in `delegate` declaration");
            return Err(());
        }
        self.bump();
        self.expect(TokenKind::Colon, "`:` after `to`")?;
        let (target_field, end) = self.expect_field_ref()?;
        Ok(DelegateDecl {
            attrs,
            methods,
            target_field,
            span: start.merge(end),
        })
    }

    fn parse_extend(&mut self) -> Result<ExtendDecl, ()> {
        self.bump(); // `extend`
        let target_ty = self.parse_type()?;
        self.skip_newlines();
        let mut methods = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
            let mattrs = self.parse_attributes()?;
            methods.push(self.parse_fn_with_attrs(false, mattrs)?);
            self.skip_newlines();
        }
        self.expect(TokenKind::KwEnd, "`end` for extend")?;
        Ok(ExtendDecl { target_ty, methods })
    }

    fn parse_extern_spec(&mut self) -> Result<ExternSpecDecl, ()> {
        self.bump(); // `extern_spec`
        self.expect(TokenKind::LParen, "`(`")?;
        let lib_name = match self.peek().clone() {
            Token {
                kind: TokenKind::StringLit(s),
                ..
            } => {
                self.bump();
                s
            }
            other => {
                self.error(
                    format!("expected library name string, found {:?}", other.kind),
                    other.span,
                );
                return Err(());
            }
        };
        let mut link_lib = None;
        if matches!(self.peek_kind(), TokenKind::Comma) {
            self.bump();
            self.skip_only_newlines();
            if self.at_ident("link") {
                self.bump();
                self.expect(TokenKind::Colon, "`:` after `link`")?;
                match self.peek().clone() {
                    Token {
                        kind: TokenKind::StringLit(s),
                        ..
                    } => {
                        self.bump();
                        link_lib = Some(s);
                    }
                    other => {
                        self.error(
                            format!("expected link library string, found {:?}", other.kind),
                            other.span,
                        );
                        return Err(());
                    }
                }
            }
        }
        self.expect(TokenKind::RParen, "`)`")?;
        self.skip_newlines();

        let mut methods = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
            let mattrs = self.parse_attributes()?;
            methods.push(self.parse_fn_with_attrs(true, mattrs)?);
            self.skip_newlines();
        }
        self.expect(TokenKind::KwEnd, "`end` for extern_spec")?;
        Ok(ExternSpecDecl {
            lib_name,
            link_lib,
            methods,
        })
    }

    fn parse_factory(&mut self, is_pub: bool) -> Result<FactoryDecl, ()> {
        let start = self.bump().span; // `factory`
        let (name, is_alias, target_struct) = if matches!(self.peek_kind(), TokenKind::Colon) {
            self.bump();
            let (alias_name, _) = self.expect_ident_like("factory alias name after `:`")?;
            self.expect(TokenKind::Comma, "`,` after factory alias")?;
            let (target, _) = self.expect_ident("target struct name")?;
            (alias_name, true, target)
        } else {
            let (target, _) = self.expect_ident("struct name in `factory`")?;
            (target.clone(), false, target)
        };

        let mut parent = None;
        if matches!(self.peek_kind(), TokenKind::Comma) {
            self.bump();
            self.skip_only_newlines();
            if self.at_ident("parent") {
                self.bump();
                self.expect(TokenKind::Colon, "`:` after `parent`")?;
                if matches!(self.peek_kind(), TokenKind::Colon) {
                    self.bump();
                    let (pname, _) = self.expect_ident_like("parent factory alias")?;
                    parent = Some(pname);
                } else {
                    let (pname, _) = self.expect_ident("parent factory name")?;
                    parent = Some(pname);
                }
            } else {
                self.error_here("expected `parent:` option in `factory` declaration");
                return Err(());
            }
        }

        self.expect(TokenKind::KwDo, "`do` for factory body")?;
        self.skip_newlines();

        let mut fields = Vec::new();
        let mut transients = Vec::new();
        let mut traits = Vec::new();
        let mut after_build = Vec::new();

        self.parse_factory_members(&mut fields, &mut transients, Some(&mut traits), &mut after_build)?;

        let end = self.expect(TokenKind::KwEnd, "`end` for factory")?.span;
        Ok(FactoryDecl {
            is_pub,
            name,
            is_alias,
            target_struct,
            parent,
            fields,
            transients,
            traits,
            after_build,
            span: start.merge(end),
        })
    }

    fn parse_factory_members(
        &mut self,
        fields: &mut Vec<FactoryFieldDecl>,
        transients: &mut Vec<FactoryTransientDecl>,
        mut traits_out: Option<&mut Vec<FactoryTraitDecl>>,
        after_build: &mut Vec<Block>,
    ) -> Result<(), ()> {
        while !matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
            self.skip_newlines();
            if matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
                break;
            }
            if matches!(self.peek_kind(), TokenKind::KwTrait) {
                let tstart = self.bump().span;
                self.expect(TokenKind::Colon, "`:` before factory trait name")?;
                let (tname, _) = self.expect_ident_like("factory trait name")?;
                self.expect(TokenKind::KwDo, "`do` for factory trait body")?;
                self.skip_newlines();
                let mut tfields = Vec::new();
                let mut ttransients = Vec::new();
                let mut tafter = Vec::new();
                self.parse_factory_members(&mut tfields, &mut ttransients, None, &mut tafter)?;
                let tend = self.expect(TokenKind::KwEnd, "`end` for factory trait")?.span;
                if let Some(ref mut tout) = traits_out {
                    tout.push(FactoryTraitDecl {
                        name: tname,
                        fields: tfields,
                        transients: ttransients,
                        after_build: tafter,
                        span: tstart.merge(tend),
                    });
                } else {
                    self.error("nested `trait` inside a factory trait is not allowed", tstart.merge(tend));
                }
            } else if self.at_ident("transient") && matches!(self.peek_at(1).kind, TokenKind::KwDo) {
                self.bump(); // `transient`
                self.bump(); // `do`
                self.skip_newlines();
                while !matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
                    let (tname, tspan) = self.expect_ident_like("transient parameter name")?;
                    if matches!(self.peek_kind(), TokenKind::Eq) {
                        self.bump();
                    }
                    let default = self.parse_expr()?;
                    let sp = tspan.merge(default.span);
                    transients.push(FactoryTransientDecl {
                        name: tname,
                        default,
                        span: sp,
                    });
                    self.skip_newlines();
                }
                self.expect(TokenKind::KwEnd, "`end` for transient block")?;
            } else if self.at_ident("sequence") && matches!(self.peek_at(1).kind, TokenKind::LParen) {
                let sstart = self.bump().span; // `sequence`
                self.bump(); // `(`
                if matches!(self.peek_kind(), TokenKind::Colon) {
                    self.bump();
                }
                let (fname, _) = self.expect_ident_like("sequence field name")?;
                self.expect(TokenKind::RParen, "`)` after sequence field name")?;
                let blk = self.parse_trailing_block()?;
                let sp = sstart.merge(blk.span);
                fields.push(FactoryFieldDecl {
                    name: fname,
                    kind: FactoryFieldKind::Sequence(blk),
                    span: sp,
                });
            } else if self.at_ident("after_build")
                && matches!(self.peek_at(1).kind, TokenKind::KwDo | TokenKind::LBrace)
            {
                self.bump(); // `after_build`
                let blk = self.parse_trailing_block()?;
                after_build.push(blk);
            } else {
                let (fname, fspan) = self.expect_ident_like("factory field name")?;
                if matches!(self.peek_kind(), TokenKind::KwDo)
                    || (matches!(self.peek_kind(), TokenKind::LBrace)
                        && !self.looks_like_map_literal())
                {
                    let blk = self.parse_trailing_block()?;
                    let sp = fspan.merge(blk.span);
                    fields.push(FactoryFieldDecl {
                        name: fname,
                        kind: FactoryFieldKind::LazyBlock(blk),
                        span: sp,
                    });
                } else {
                    if matches!(self.peek_kind(), TokenKind::Eq) {
                        self.bump();
                    }
                    let val = self.parse_expr()?;
                    let sp = fspan.merge(val.span);
                    fields.push(FactoryFieldDecl {
                        name: fname,
                        kind: FactoryFieldKind::Expr(val),
                        span: sp,
                    });
                }
            }
            self.skip_newlines();
        }
        Ok(())
    }

    // ==================== Functions & Contracts ====================

    fn parse_fn(&mut self, allow_abstract: bool) -> Result<FnDecl, ()> {
        self.parse_fn_with_attrs(allow_abstract, Vec::new())
    }

    fn parse_fn_with_attrs(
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

    fn parse_opt_trusted_reason(&mut self) -> Result<String, ()> {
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

    fn parse_param(&mut self, inline_contracts: &mut Vec<ContractClause>) -> Result<Param, ()> {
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

    fn at_contract_clause(&self) -> bool {
        matches!(
            self.peek_kind(),
            TokenKind::Ident(s)
                if matches!(s.as_str(), "requires" | "ensures" | "invariant" | "decreases")
        )
    }

    fn parse_contract_clauses(&mut self) -> Result<Vec<ContractClause>, ()> {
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

    // ==================== Generics & Types ====================

    fn parse_opt_generic_params(&mut self) -> Result<Vec<GenericParam>, ()> {
        if !matches!(self.peek_kind(), TokenKind::LBracket) {
            return Ok(Vec::new());
        }
        self.bump();
        let mut params = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
            let start = self.peek().span;
            if matches!(self.peek_kind(), TokenKind::KwConst) {
                self.bump();
                let (name, _) = self.expect_ident("const generic name")?;
                self.expect(TokenKind::Colon, "`:`")?;
                let ty = self.parse_type()?;
                let span = start.merge(ty.span);
                params.push(GenericParam::Const { name, ty, span });
            } else {
                let (name, nspan) = self.expect_ident("generic parameter name")?;
                let mut bounds = Vec::new();
                if matches!(self.peek_kind(), TokenKind::Colon) {
                    self.bump();
                    bounds.push(self.parse_type_bound()?);
                    while matches!(self.peek_kind(), TokenKind::Plus) {
                        self.bump();
                        bounds.push(self.parse_type_bound()?);
                    }
                }
                let span = bounds
                    .last()
                    .map(|b| nspan.merge(b.span))
                    .unwrap_or(nspan);
                params.push(GenericParam::Type { name, bounds, span });
            }
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RBracket, "`]`")?;
        Ok(params)
    }

    fn parse_type_bound(&mut self) -> Result<TypeExpr, ()> {
        let start = self.peek().span;
        if self.at_ident("any") {
            self.bump();
            let inner = self.parse_type_bound()?;
            let span = start.merge(inner.span);
            return Ok(TypeExpr {
                kind: TypeKind::Any(Box::new(inner)),
                span,
            });
        }
        if matches!(self.peek_kind(), TokenKind::KwMut) {
            self.bump();
            let inner = self.parse_type_bound()?;
            let span = start.merge(inner.span);
            return Ok(TypeExpr {
                kind: TypeKind::Mut(Box::new(inner)),
                span,
            });
        }
        self.parse_type_atom()
    }

    fn parse_type(&mut self) -> Result<TypeExpr, ()> {
        if !self.enter_depth() {
            return Err(());
        }
        let res = self.parse_type_inner();
        self.depth -= 1;
        res
    }

    fn parse_type_inner(&mut self) -> Result<TypeExpr, ()> {
        let start = self.peek().span;
        if self.at_ident("any") {
            self.bump();
            let inner = self.parse_type()?;
            let span = start.merge(inner.span);
            return Ok(TypeExpr {
                kind: TypeKind::Any(Box::new(inner)),
                span,
            });
        }
        if matches!(self.peek_kind(), TokenKind::KwMut) {
            self.bump();
            let inner = self.parse_type()?;
            let span = start.merge(inner.span);
            return Ok(TypeExpr {
                kind: TypeKind::Mut(Box::new(inner)),
                span,
            });
        }

        let first = self.parse_type_atom()?;
        if matches!(self.peek_kind(), TokenKind::Plus) {
            let mut items = vec![first];
            while matches!(self.peek_kind(), TokenKind::Plus) {
                self.bump();
                items.push(self.parse_type_atom()?);
            }
            let span = items.first().unwrap().span.merge(items.last().unwrap().span);
            return Ok(TypeExpr {
                kind: TypeKind::Sum(items),
                span,
            });
        }
        Ok(first)
    }

    fn parse_type_atom(&mut self) -> Result<TypeExpr, ()> {
        let start = self.peek().span;
        let mut ty = if matches!(self.peek_kind(), TokenKind::LParen) {
            self.bump();
            let mut elems = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                elems.push(self.parse_type()?);
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            let end = self.expect(TokenKind::RParen, "`)`")?.span;
            if matches!(self.peek_kind(), TokenKind::Arrow) {
                self.bump();
                let ret = self.parse_type()?;
                let fspan = start.merge(ret.span);
                TypeExpr {
                    kind: TypeKind::Fn {
                        params: elems,
                        ret: Box::new(ret),
                    },
                    span: fspan,
                }
            } else {
                TypeExpr {
                    kind: TypeKind::Tuple(elems),
                    span: start.merge(end),
                }
            }
        } else {
            let (first, mut end) = self.expect_ident("type name")?;
            if matches!(first.as_str(), "Fn" | "FnPtr")
                && matches!(self.peek_kind(), TokenKind::LParen)
            {
                self.bump(); // `(`
                let mut params = Vec::new();
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    params.push(self.parse_type()?);
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                end = self.expect(TokenKind::RParen, "`)` in `Fn(...)` type")?.span;
                let ret = if matches!(self.peek_kind(), TokenKind::Arrow) {
                    self.bump();
                    let r = self.parse_type()?;
                    end = r.span;
                    r
                } else {
                    TypeExpr {
                        kind: TypeKind::Named {
                            path: vec!["Unit".to_string()],
                            args: Vec::new(),
                        },
                        span: end,
                    }
                };
                TypeExpr {
                    kind: TypeKind::Fn {
                        params,
                        ret: Box::new(ret),
                    },
                    span: start.merge(end),
                }
            } else {
                let mut path = vec![first];
                while matches!(self.peek_kind(), TokenKind::ColonColon | TokenKind::Dot) {
                    self.bump();
                    let (seg, sp) = self.expect_ident("type path segment")?;
                    path.push(seg);
                    end = sp;
                }
                let mut args = Vec::new();
                if matches!(self.peek_kind(), TokenKind::LBracket) {
                    args = self.parse_type_args(&mut end)?;
                }
                TypeExpr {
                    kind: TypeKind::Named { path, args },
                    span: start.merge(end),
                }
            }
        };

        while matches!(self.peek_kind(), TokenKind::Question) {
            let q = self.bump().span;
            let span = ty.span.merge(q);
            ty = TypeExpr {
                kind: TypeKind::Optional(Box::new(ty)),
                span,
            };
        }

        Ok(ty)
    }

    fn parse_type_args(&mut self, end_span: &mut Span) -> Result<Vec<TypeArg>, ()> {
        self.expect(TokenKind::LBracket, "`[`")?;
        let mut args = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
            args.push(self.parse_type_arg()?);
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        *end_span = self.expect(TokenKind::RBracket, "`]`")?.span;
        Ok(args)
    }

    fn is_const_ident_name(s: &str) -> bool {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    }

    fn lparen_starts_const_expr(&self) -> bool {
        if !matches!(self.peek_kind(), TokenKind::LParen) {
            return false;
        }
        // Scan balanced parens: tuple types `(A, B)` contain a top-level comma or non-const type names;
        // parenthesized const expressions like `(N + 1)` or `(2 * 4)` have no top-level comma and start with
        // an integer literal, unary `-`, nested `(`, or all-uppercase const identifier.
        let starts_like_const = match &self.peek_at(1).kind {
            TokenKind::IntLit(_) | TokenKind::Minus | TokenKind::LParen => true,
            TokenKind::Ident(s) => Self::is_const_ident_name(s),
            _ => false,
        };
        if !starts_like_const {
            return false;
        }
        let mut depth = 0usize;
        let mut k = 0usize;
        loop {
            match &self.peek_at(k).kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return true;
                    }
                }
                TokenKind::Comma if depth == 1 => return false,
                TokenKind::Eof => return false,
                _ => {}
            }
            k += 1;
        }
    }

    fn parse_type_arg(&mut self) -> Result<TypeArg, ()> {
        // Const expressions like `256`, `N + 1`, `(N + 1) * 2`, or `BLOCK_SIZE * CAPACITY`.
        // Disambiguate `(A, B)` tuple types and `Display + Eq` sum types from const expressions.
        let is_const_expr = matches!(self.peek_kind(), TokenKind::IntLit(_))
            || self.lparen_starts_const_expr()
            || match (self.peek_kind(), &self.peek_at(1).kind) {
                (
                    TokenKind::Ident(_),
                    TokenKind::Star
                    | TokenKind::Minus
                    | TokenKind::Slash
                    | TokenKind::Percent
                    | TokenKind::Shl
                    | TokenKind::Shr,
                ) => true,
                (TokenKind::Ident(lhs), TokenKind::Plus) if Self::is_const_ident_name(lhs) => {
                    match &self.peek_at(2).kind {
                        TokenKind::IntLit(_) | TokenKind::LParen | TokenKind::Minus => true,
                        TokenKind::Ident(rhs) => Self::is_const_ident_name(rhs),
                        _ => false,
                    }
                }
                (TokenKind::Ident(_), TokenKind::ColonColon) => {
                    matches!(&self.peek_at(2).kind, TokenKind::Ident(rhs) if Self::is_const_ident_name(rhs))
                }
                _ => false,
            };
        if is_const_expr {
            Ok(TypeArg::ConstExpr(self.parse_expr()?))
        } else {
            Ok(TypeArg::Type(self.parse_type()?))
        }
    }

    // ==================== Statements ====================

    fn parse_block_until_end(&mut self) -> Result<Vec<Stmt>, ()> {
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
            stmts.push(self.parse_stmt()?);
            self.skip_newlines();
        }
        if self.depth_exceeded {
            return Err(());
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ()> {
        if !self.enter_depth() {
            return Err(());
        }
        let res = self.parse_stmt_with_attrs();
        self.depth -= 1;
        res
    }

    fn parse_stmt_with_attrs(&mut self) -> Result<Stmt, ()> {
        let attrs = self.parse_attributes()?;
        let mut stmt = self.parse_stmt_inner()?;
        if !attrs.is_empty() {
            stmt.span = attrs[0].span.merge(stmt.span);
            stmt.attrs = attrs;
        }
        Ok(stmt)
    }

    fn parse_stmt_inner(&mut self) -> Result<Stmt, ()> {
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

    fn parse_return_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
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

    fn parse_break_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let guard = self.parse_opt_postfix_guard()?;
        let end = self.tokens[self.pos.saturating_sub(1)].span;
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Break { guard },
            span: start.merge(end),
        })
    }

    fn parse_next_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let guard = self.parse_opt_postfix_guard()?;
        let end = self.tokens[self.pos.saturating_sub(1)].span;
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Next { guard },
            span: start.merge(end),
        })
    }

    fn parse_while_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let cond = self.parse_expr()?;
        self.skip_newlines();
        let contracts = self.parse_contract_clauses()?;
        let body = self.parse_block_until_end()?;
        let end = self.expect(TokenKind::KwEnd, "`end` for while")?.span;
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::While {
                cond,
                contracts,
                body,
            },
            span: start.merge(end),
        })
    }

    fn parse_for_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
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

    fn parse_defer_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let (body, end) = self.parse_braced_or_do_body()?;
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Defer(body),
            span: start.merge(end),
        })
    }

    fn parse_proof_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
        self.bump();
        let (body, end) = self.parse_braced_or_do_body()?;
        Ok(Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Proof(body),
            span: start.merge(end),
        })
    }

    fn parse_expr_or_assign_stmt(&mut self, start: Span) -> Result<Stmt, ()> {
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

    fn can_start_command_arg(&self) -> bool {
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
    fn parse_command_call_if_applicable(&mut self, expr: Expr) -> Result<Expr, ()> {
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

    fn try_parse_struct_destructure(&mut self) -> Option<(Vec<(String, String)>, Span)> {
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

    fn maybe_wrap_postfix_guard(&mut self, stmt: Stmt) -> Result<Stmt, ()> {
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

    fn parse_for_pattern(&mut self) -> Result<Pattern, ()> {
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

    fn parse_opt_postfix_guard(&mut self) -> Result<Option<PostfixGuard>, ()> {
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

    fn parse_braced_or_do_body(&mut self) -> Result<(Vec<Stmt>, Span), ()> {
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

    // ==================== Expressions (Pratt) ====================

    fn parse_expr(&mut self) -> Result<Expr, ()> {
        let expr = self.parse_prec(1)?;
        if matches!(self.peek_kind(), TokenKind::KwOr) {
            self.parse_or_control(expr)
        } else {
            Ok(expr)
        }
    }

    fn parse_or_control(&mut self, expr: Expr) -> Result<Expr, ()> {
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

    fn infix_bp(kind: &TokenKind) -> Option<(u8, u8)> {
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

    fn is_chainable_cmp(kind: &TokenKind) -> bool {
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

    fn token_to_binop(kind: &TokenKind) -> Option<BinOp> {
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

    fn parse_prec(&mut self, min_bp: u8) -> Result<Expr, ()> {
        if !self.enter_depth() {
            return Err(());
        }
        let res = self.parse_prec_inner(min_bp);
        self.depth -= 1;
        res
    }

    fn parse_prec_inner(&mut self, min_bp: u8) -> Result<Expr, ()> {
        let lhs = self.parse_prefix()?;
        self.parse_prec_tail(lhs, min_bp)
    }

    fn parse_prec_tail(&mut self, mut lhs: Expr, min_bp: u8) -> Result<Expr, ()> {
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

    fn parse_prefix(&mut self) -> Result<Expr, ()> {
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

    fn parse_prefix_inner(&mut self) -> Result<Expr, ()> {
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

    fn can_start_yield_arg(kind: &TokenKind) -> bool {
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

    fn parse_do_lambda(&mut self) -> Result<Expr, ()> {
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

    fn parse_lambda(&mut self) -> Result<Expr, ()> {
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

    fn parse_forall(&mut self) -> Result<Expr, ()> {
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

    fn parse_postfix(&mut self) -> Result<Expr, ()> {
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

    fn parse_postfix_tail(&mut self, mut expr: Expr) -> Result<Expr, ()> {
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
                        self.error(
                            "cannot pass both `&:method` and a trailing block",
                            tb.span,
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

    fn is_simd_type_alias(name: &str) -> bool {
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

    fn looks_like_type_arg_start(&self) -> bool {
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

    fn bracket_follower(&self) -> Option<&TokenKind> {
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

    fn looks_like_fn_type_args(&self) -> bool {
        if !self.looks_like_type_arg_start() {
            return false;
        }
        matches!(
            self.bracket_follower(),
            Some(TokenKind::LParen | TokenKind::KwDo | TokenKind::LBrace)
        )
    }

    fn looks_like_type_inst_brackets(&self) -> bool {
        if !self.looks_like_type_arg_start() {
            return false;
        }
        matches!(
            self.bracket_follower(),
            Some(TokenKind::Dot | TokenKind::ColonColon | TokenKind::LParen)
        )
    }

    fn parse_call_args(&mut self) -> Result<(Vec<Arg>, Option<Block>, Span), ()> {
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
                    self.error("duplicate `&:method` block argument", blk_span);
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

    fn looks_like_map_literal(&self) -> bool {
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

    fn parse_opt_trailing_block(&mut self) -> Result<Option<Block>, ()> {
        if matches!(self.peek_kind(), TokenKind::KwDo)
            || (matches!(self.peek_kind(), TokenKind::LBrace) && !self.looks_like_map_literal())
        {
            Ok(Some(self.parse_trailing_block()?))
        } else {
            Ok(None)
        }
    }

    fn parse_trailing_block(&mut self) -> Result<Block, ()> {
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

    fn parse_primary(&mut self) -> Result<Expr, ()> {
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
                self.error(
                    format!("expected expression, found {:?}", tok.kind),
                    tok.span,
                );
                Err(())
            }
        }
    }

    fn parse_dispatch_cpu(&mut self, start_span: Span) -> Result<Expr, ()> {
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

    fn parse_dispatch_gpu(&mut self, start_span: Span) -> Result<Expr, ()> {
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

    fn parse_paren_expr(&mut self, start_span: Span) -> Result<Expr, ()> {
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
            self.error(
                "assignment `=` is not allowed inside parentheses; use `==` for equality or a statement block for assignment",
                eq_span,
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

    fn parse_array_lit(&mut self, start_span: Span) -> Result<Expr, ()> {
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

    fn parse_yield_expr(&mut self) -> Result<Expr, ()> {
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

    fn parse_map_lit(&mut self) -> Result<Expr, ()> {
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

    fn parse_interpolated_string(&mut self, prefix: String, start: Span) -> Result<Expr, ()> {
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
                    self.error(
                        format!(
                            "expected closing `}}` in string interpolation, found {:?}",
                            other.kind
                        ),
                        other.span,
                    );
                    return Err(());
                }
            }
        }
    }

    fn parse_if_expr(&mut self) -> Result<Expr, ()> {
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

    fn parse_if_cond(&mut self) -> Result<IfCond, ()> {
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
        Ok(IfCond::Expr(self.parse_expr()?))
    }

    fn parse_if_branch(&mut self) -> Result<Vec<Stmt>, ()> {
        if matches!(self.peek_kind(), TokenKind::KwThen) {
            self.bump();
        }
        self.parse_block_until_end()
    }

    fn parse_match_expr(&mut self) -> Result<Expr, ()> {
        let start = if matches!(self.peek_kind(), TokenKind::KwMatch | TokenKind::KwCase) {
            self.bump().span
        } else {
            self.error_here(format!(
                "expected `match` or `case`, found {:?}",
                self.peek_kind()
            ));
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

    fn parse_when_pattern(&mut self) -> Result<Pattern, ()> {
        let first = self.parse_pattern()?;
        if matches!(self.peek_kind(), TokenKind::Comma) {
            let mut pats = vec![first];
            while matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                self.skip_only_newlines();
                pats.push(self.parse_pattern()?);
            }
            Ok(Pattern::Or(pats))
        } else {
            Ok(first)
        }
    }

    fn parse_pattern_bound_expr(&mut self) -> Result<Expr, ()> {
        if matches!(self.peek_kind(), TokenKind::Minus) {
            let start = self.bump().span;
            let inner = self.parse_pattern_bound_expr()?;
            let span = start.merge(inner.span);
            return Ok(Expr {
                kind: ExprKind::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(inner),
                },
                span,
            });
        }
        let mut expr = self.parse_primary()?;
        loop {
            if matches!(self.peek_kind(), TokenKind::ColonColon) {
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
            } else if matches!(self.peek_kind(), TokenKind::Dot) {
                self.bump();
                let (field, fspan) = self.expect_ident_like("constant or field name")?;
                let span = expr.span.merge(fspan);
                expr = Expr {
                    kind: ExprKind::FieldAccess {
                        base: Box::new(expr),
                        field,
                        safe_nav: false,
                    },
                    span,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_pattern(&mut self) -> Result<Pattern, ()> {
        if !self.enter_depth() {
            return Err(());
        }
        let res = self.parse_pattern_inner();
        self.depth -= 1;
        res
    }

    fn parse_pattern_inner(&mut self) -> Result<Pattern, ()> {
        match self.peek().clone() {
            Token {
                kind: TokenKind::Ident(s),
                ..
            } if s == "_" => {
                self.bump();
                Ok(Pattern::Wildcard)
            }
            Token {
                kind: TokenKind::Ident(first),
                span: first_span,
            } => {
                self.bump();
                let mut path = vec![first.clone()];
                let mut expr = Expr {
                    kind: ExprKind::Ident(first),
                    span: first_span,
                };
                if matches!(self.peek_kind(), TokenKind::Dot) {
                    while matches!(self.peek_kind(), TokenKind::Dot) {
                        self.bump();
                        let (field, fspan) = self.expect_ident_like("constant or field name")?;
                        path.push(field.clone());
                        let span = expr.span.merge(fspan);
                        expr = Expr {
                            kind: ExprKind::FieldAccess {
                                base: Box::new(expr),
                                field,
                                safe_nav: false,
                            },
                            span,
                        };
                    }
                    if !matches!(self.peek_kind(), TokenKind::ColonColon) {
                        if matches!(
                            self.peek_kind(),
                            TokenKind::DotDot | TokenKind::DotDotEq | TokenKind::DotDotDot
                        ) {
                            let op_kind = self.bump().kind;
                            let inclusive =
                                matches!(op_kind, TokenKind::DotDot | TokenKind::DotDotEq);
                            let end = self.parse_pattern_bound_expr()?;
                            return Ok(Pattern::Range {
                                start: Box::new(expr),
                                end: Box::new(end),
                                inclusive,
                            });
                        }
                        return Ok(Pattern::Literal(expr));
                    }
                }
                while matches!(self.peek_kind(), TokenKind::ColonColon) {
                    self.bump();
                    let (seg, seg_span) = self.expect_ident("pattern segment")?;
                    path.push(seg.clone());
                    let span = expr.span.merge(seg_span);
                    expr = Expr {
                        kind: ExprKind::Path {
                            base: Box::new(expr),
                            member: seg,
                        },
                        span,
                    };
                }
                if matches!(self.peek_kind(), TokenKind::LParen) {
                    self.bump();
                    let mut args = Vec::new();
                    while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                        args.push(self.parse_pattern()?);
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    self.expect(TokenKind::RParen, "`)`")?;
                    Ok(Pattern::Variant { path, args })
                } else if matches!(
                    self.peek_kind(),
                    TokenKind::DotDot | TokenKind::DotDotEq | TokenKind::DotDotDot
                ) {
                    let op_kind = self.bump().kind;
                    let inclusive = matches!(op_kind, TokenKind::DotDot | TokenKind::DotDotEq);
                    let end = self.parse_pattern_bound_expr()?;
                    Ok(Pattern::Range {
                        start: Box::new(expr),
                        end: Box::new(end),
                        inclusive,
                    })
                } else if path.len() > 1
                    || path[0]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_uppercase())
                {
                    Ok(Pattern::Variant {
                        path,
                        args: Vec::new(),
                    })
                } else {
                    Ok(Pattern::Ident(path.into_iter().next().unwrap()))
                }
            }
            Token {
                kind: TokenKind::LParen,
                ..
            } => {
                self.bump();
                let mut elems = Vec::new();
                let mut saw_comma = false;
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    elems.push(self.parse_pattern()?);
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        saw_comma = true;
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect(TokenKind::RParen, "`)`")?;
                if !saw_comma && elems.len() == 1 {
                    Ok(elems.into_iter().next().unwrap())
                } else {
                    Ok(Pattern::Tuple(elems))
                }
            }
            _ => {
                let start_expr = self.parse_pattern_bound_expr()?;
                if matches!(
                    self.peek_kind(),
                    TokenKind::DotDot | TokenKind::DotDotEq | TokenKind::DotDotDot
                ) {
                    let op_kind = self.bump().kind;
                    let inclusive = matches!(op_kind, TokenKind::DotDot | TokenKind::DotDotEq);
                    let end_expr = self.parse_pattern_bound_expr()?;
                    Ok(Pattern::Range {
                        start: Box::new(start_expr),
                        end: Box::new(end_expr),
                        inclusive,
                    })
                } else {
                    Ok(Pattern::Literal(start_expr))
                }
            }
        }
    }
}

fn pattern_binds_name(pat: &Pattern, target: &str) -> bool {
    match pat {
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => false,
        Pattern::Ident(name) => name == target,
        Pattern::Tuple(pats) | Pattern::Or(pats) => {
            pats.iter().any(|p| pattern_binds_name(p, target))
        }
        Pattern::Variant { args, .. } => args.iter().any(|p| pattern_binds_name(p, target)),
    }
}

fn pattern_references_it(pat: &Pattern) -> bool {
    match pat {
        Pattern::Wildcard | Pattern::Ident(_) => false,
        Pattern::Literal(e) => expr_references_unbound_it(e),
        Pattern::Range { start, end, .. } => {
            expr_references_unbound_it(start) || expr_references_unbound_it(end)
        }
        Pattern::Tuple(pats) | Pattern::Or(pats) => pats.iter().any(pattern_references_it),
        Pattern::Variant { args, .. } => args.iter().any(pattern_references_it),
    }
}

fn block_references_unbound_it(stmts: &[Stmt]) -> bool {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Expr(e) => {
                if expr_references_unbound_it(e) {
                    return true;
                }
            }
            StmtKind::TypedLet { name, value, .. } => {
                if expr_references_unbound_it(value) {
                    return true;
                }
                if name == "it" {
                    return false;
                }
            }
            StmtKind::Assign { target, op, value } => {
                if expr_references_unbound_it(value) {
                    return true;
                }
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let ExprKind::Ident(name) = &lhs.kind {
                            if name == "it" {
                                // `it = ...` introduces/shadows `it`, while `it += ...` reads it first.
                                return *op != AssignOp::Assign;
                            }
                        } else if expr_references_unbound_it(lhs) {
                            return true;
                        }
                    }
                    AssignTarget::Tuple(names) => {
                        if names.iter().any(|n| n == "it") {
                            return false;
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        let mut shadows = false;
                        for t in targets {
                            if let ExprKind::Ident(name) = &t.kind {
                                if name == "it" {
                                    shadows = true;
                                }
                            } else if expr_references_unbound_it(t) {
                                return true;
                            }
                        }
                        if shadows {
                            return false;
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        if fields.iter().any(|(_, binding)| binding == "it") {
                            return false;
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if value.as_ref().is_some_and(expr_references_unbound_it) {
                    return true;
                }
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    if expr_references_unbound_it(c) {
                        return true;
                    }
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    if expr_references_unbound_it(c) {
                        return true;
                    }
                }
            }
            StmtKind::While {
                cond,
                contracts,
                body,
            } => {
                if expr_references_unbound_it(cond)
                    || contracts.iter().any(|c| expr_references_unbound_it(&c.expr))
                    || block_references_unbound_it(body)
                {
                    return true;
                }
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                if expr_references_unbound_it(iter) || pattern_references_it(pattern) {
                    return true;
                }
                if !pattern_binds_name(pattern, "it") && block_references_unbound_it(body) {
                    return true;
                }
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                if block_references_unbound_it(body) {
                    return true;
                }
            }
        }
    }
    false
}

fn expr_references_unbound_it(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Ident(name) => name == "it",
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::Nil
        | ExprKind::StringLit(_)
        | ExprKind::Symbol(_)
        | ExprKind::FieldRef(_) => false,
        ExprKind::InterpolatedString(parts) => parts.iter().any(|p| match p {
            StringPart::Literal(_) => false,
            StringPart::Expr(e) => expr_references_unbound_it(e),
        }),
        ExprKind::ArrayLit(elems) | ExprKind::Tuple(elems) | ExprKind::Yield(elems) => {
            elems.iter().any(expr_references_unbound_it)
        }
        ExprKind::MapLit(entries) => entries
            .iter()
            .any(|(k, v)| expr_references_unbound_it(k) || expr_references_unbound_it(v)),
        ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => expr_references_unbound_it(expr),
        ExprKind::Binary { left, right, .. } => {
            expr_references_unbound_it(left) || expr_references_unbound_it(right)
        }
        ExprKind::Range { start, end, .. } => {
            start.as_deref().is_some_and(expr_references_unbound_it)
                || end.as_deref().is_some_and(expr_references_unbound_it)
        }
        ExprKind::Path { base, .. }
        | ExprKind::FieldAccess { base, .. }
        | ExprKind::MethodRef { receiver: base, .. } => {
            expr_references_unbound_it(base)
        }
        ExprKind::Index { base, index } => {
            expr_references_unbound_it(base) || expr_references_unbound_it(index)
        }
        ExprKind::StructUpdate { base, updates } => {
            expr_references_unbound_it(base)
                || updates.iter().any(|(_, v)| expr_references_unbound_it(v))
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            // A direct call `it(...)` (e.g. RSpec `describe("...") do it("...") do ... end end`)
            // invokes a function named `it`, rather than referencing an implicit `it` block parameter.
            let callee_is_it_fn_call = matches!(&callee.kind, ExprKind::Ident(n) if n == "it");
            if (!callee_is_it_fn_call && expr_references_unbound_it(callee))
                || args.iter().any(|a| expr_references_unbound_it(&a.value))
            {
                return true;
            }
            if let Some(b) = block {
                if !b.params.iter().any(|p| p == "it") && block_references_unbound_it(&b.body) {
                    return true;
                }
            }
            false
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let check_cond_binds_it = |c: &IfCond| -> Option<bool> {
                match c {
                    IfCond::Expr(e) => {
                        if expr_references_unbound_it(e) {
                            None
                        } else {
                            Some(false)
                        }
                    }
                    IfCond::Binding { pattern, value } => {
                        if expr_references_unbound_it(value) || pattern_references_it(pattern) {
                            None
                        } else {
                            Some(pattern_binds_name(pattern, "it"))
                        }
                    }
                }
            };
            let Some(then_bound) = check_cond_binds_it(cond.as_ref()) else {
                return true;
            };
            if !then_bound && block_references_unbound_it(then_branch) {
                return true;
            }
            for (ec, eb) in elsifs {
                let Some(eb_bound) = check_cond_binds_it(ec) else {
                    return true;
                };
                if !eb_bound && block_references_unbound_it(eb) {
                    return true;
                }
            }
            if let Some(eb) = else_branch {
                if block_references_unbound_it(eb) {
                    return true;
                }
            }
            false
        }
        ExprKind::Match { scrutinee, arms } => {
            if expr_references_unbound_it(scrutinee) {
                return true;
            }
            for arm in arms {
                if pattern_references_it(&arm.pattern) {
                    return true;
                }
                if !pattern_binds_name(&arm.pattern, "it") && block_references_unbound_it(&arm.body)
                {
                    return true;
                }
            }
            false
        }
        ExprKind::OrControl { expr, fallback } => {
            if expr_references_unbound_it(expr) {
                return true;
            }
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => expr_references_unbound_it(e),
                OrFallback::Block(stmts) => block_references_unbound_it(stmts),
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => false,
            }
        }
        ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } => {
            !params.iter().any(|p| p == "it")
                && (expr_references_unbound_it(body)
                    || block_body
                        .as_ref()
                        .is_some_and(|s| block_references_unbound_it(s)))
        }
        ExprKind::TrustedBlock { body, .. }
        | ExprKind::SaturatingBlock { body }
        | ExprKind::FastMathBlock { body } => {
            block_references_unbound_it(body)
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            arms.iter().any(|a| block_references_unbound_it(&a.body))
                || block_references_unbound_it(fallback)
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            arms.iter().any(|a| block_references_unbound_it(&a.body))
                || block_references_unbound_it(fallback)
        }
        ExprKind::Forall { var, domain, body } => {
            expr_references_unbound_it(domain) || (var != "it" && expr_references_unbound_it(body))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn examples_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("examples")
    }

    #[test]
    fn parses_all_six_example_files() {
        let dir = examples_dir();
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .expect("examples directory should exist")
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "dm"))
            .collect();
        entries.sort();

        assert!(entries.len() >= 6, "expected at least 6 .dm example files, found {}", entries.len());

        for path in entries {
            let src = std::fs::read_to_string(&path).expect("failed to read example");
            let name = path.file_name().unwrap().to_string_lossy();
            match parse_str(&src) {
                Ok(program) => {
                    let s = program.summarize();
                    assert!(s.module.is_some(), "{name} should declare a module");
                    assert!(s.fns > 0, "{name} should contain functions");
                }
                Err(errs) => {
                    let rendered: Vec<_> = errs.iter().map(|e| e.render(&name, &src)).collect();
                    panic!("Failed to parse {name}:\n{}", rendered.join("\n\n"));
                }
            }
        }
    }

    #[test]
    fn distinguishes_predicate_suffix_and_optional_type() {
        let src = r#"
module Sanity
def check(x: StrView?) -> Bool
  x&.empty? ?? true
end
"#;
        let prog = parse_str(src).expect("should parse cleanly");
        assert_eq!(prog.summarize().fns, 1);
    }

    #[test]
    fn parses_nested_string_interpolation() {
        let src = r#"
module Interp
def greet(name: StrView, count: Int64) -> String
  "Hello #{name.take_chars(10)} (#{count + 1})"
end
"#;
        let prog = parse_str(src).expect("should parse interpolated string");
        assert_eq!(prog.summarize().fns, 1);
    }

    #[test]
    fn reports_diagnostic_with_line_and_column() {
        let src = "module Bad\ndef broken(x: )\n";
        let errs = parse_str(src).expect_err("should fail on missing parameter type");
        let rendered = errs[0].render("bad.dm", src);
        assert!(rendered.contains("bad.dm:2:"), "rendered:\n{rendered}");
    }

    fn first_fn(src: &str) -> FnDecl {
        let prog = parse_str(src).unwrap_or_else(|errs| {
            let rendered: Vec<_> = errs.iter().map(|e| e.render("test.dm", src)).collect();
            panic!("parse failed:\n{}", rendered.join("\n\n"));
        });
        prog.items
            .into_iter()
            .find_map(|it| match it.kind {
                ItemKind::Fn(f) => Some(f),
                _ => None,
            })
            .expect("expected a function item")
    }

    fn first_fn_stmts(src: &str) -> Vec<Stmt> {
        match first_fn(src).body.expect("expected fn body") {
            FnBody::Block(stmts) => stmts,
            FnBody::Expr(e) => vec![Stmt {
                attrs: Vec::new(),
                span: e.span,
                kind: StmtKind::Expr(e),
            }],
        }
    }

    #[test]
    fn parses_all_workspace_dm_files_without_regressions() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..");
        let mut files = Vec::new();
        fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
            let Ok(rd) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|e| e == "dm") {
                    out.push(p);
                }
            }
        }
        for sub in ["examples", "std", "programs"] {
            walk(&root.join(sub), &mut files);
        }
        files.sort();
        assert!(files.len() >= 80, "expected >= 80 .dm files, found {}", files.len());
        for path in files {
            let src = std::fs::read_to_string(&path).expect("read .dm");
            if let Err(errs) = parse_str(&src) {
                let name = path.display().to_string();
                let rendered: Vec<_> = errs.iter().map(|e| e.render(&name, &src)).collect();
                panic!("Regression parsing {name}:\n{}", rendered.join("\n\n"));
            }
        }
    }

    #[test]
    fn ternary_desugars_to_if_and_respects_predicates_and_symbols() {
        let stmts = first_fn_stmts(
            r#"
def t(a: Int64, b: Int64, ok: Bool, s: StrView?) -> Int64
  x = a < b ? a : b
  y = ok ? :yes : :no
  z = s&.empty? ? 0 : 1
  w = a ? b : ok ? 1 : 2
  x
end
"#,
        );
        // x = a < b ? a : b
        match &stmts[0].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                } => {
                    assert!(matches!(
                        cond.as_ref(),
                        IfCond::Expr(Expr {
                            kind: ExprKind::Binary { op: BinOp::Lt, .. },
                            ..
                        })
                    ));
                    assert_eq!(then_branch.len(), 1);
                    assert!(elsifs.is_empty());
                    assert_eq!(else_branch.as_ref().unwrap().len(), 1);
                }
                other => panic!("expected If, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
        // y = ok ? :yes : :no
        match &stmts[1].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::If {
                    then_branch,
                    else_branch,
                    ..
                } => {
                    assert!(matches!(
                        &then_branch[0].kind,
                        StmtKind::Expr(Expr {
                            kind: ExprKind::Symbol(s),
                            ..
                        }) if s == "yes"
                    ));
                    assert!(matches!(
                        &else_branch.as_ref().unwrap()[0].kind,
                        StmtKind::Expr(Expr {
                            kind: ExprKind::Symbol(s),
                            ..
                        }) if s == "no"
                    ));
                }
                other => panic!("expected If, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
        // w = a ? b : (ok ? 1 : 2) (right-assoc)
        match &stmts[3].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::If { else_branch, .. } => {
                    assert!(matches!(
                        &else_branch.as_ref().unwrap()[0].kind,
                        StmtKind::Expr(Expr {
                            kind: ExprKind::If { .. },
                            ..
                        })
                    ));
                }
                other => panic!("expected right-assoc If, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
    }

    #[test]
    fn chained_comparisons_desugar_to_logical_and() {
        let f = first_fn(
            r#"
verified def clamp_check(bits: Int64, lo: Int64, hi: Int64) -> Bool
  requires 0 <= bits <= 8
  lo <= bits < hi && bits == bits == bits
end
"#,
        );
        // requires 0 <= bits <= 8 -> (0 <= bits) && (bits <= 8)
        match &f.contracts[0].expr.kind {
            ExprKind::Binary {
                op: BinOp::And,
                left,
                right,
            } => {
                assert!(matches!(
                    &left.kind,
                    ExprKind::Binary { op: BinOp::Le, .. }
                ));
                assert!(matches!(
                    &right.kind,
                    ExprKind::Binary { op: BinOp::Le, .. }
                ));
            }
            other => panic!("expected desugared And chain, got {other:?}"),
        }
    }

    #[test]
    fn case_is_alias_for_match_with_or_and_range_patterns() {
        let stmts = first_fn_stmts(
            r#"
def days(m: Int64) -> Int64
  case m
  when 4, 6, 9, 11 then 30
  when 0..9 then 1
  when 10..=20 then 2
  when 21...30 then 3
  when -5..-1 then -1
  when _ then 31
  end
end
"#,
        );
        match &stmts[0].kind {
            StmtKind::Expr(Expr {
                kind: ExprKind::Match { arms, .. },
                ..
            }) => {
                assert_eq!(arms.len(), 6);
                assert!(matches!(&arms[0].pattern, Pattern::Or(ps) if ps.len() == 4));
                assert!(matches!(
                    &arms[1].pattern,
                    Pattern::Range {
                        inclusive: true,
                        ..
                    }
                ));
                assert!(matches!(
                    &arms[2].pattern,
                    Pattern::Range {
                        inclusive: true,
                        ..
                    }
                ));
                assert!(matches!(
                    &arms[3].pattern,
                    Pattern::Range {
                        inclusive: false,
                        ..
                    }
                ));
                assert!(matches!(
                    &arms[4].pattern,
                    Pattern::Range {
                        inclusive: true,
                        ..
                    }
                ));
                assert!(matches!(&arms[5].pattern, Pattern::Wildcard));
            }
            other => panic!("expected Match from case, got {other:?}"),
        }
    }

    #[test]
    fn named_argument_shorthand_desugars() {
        let stmts = first_fn_stmts(
            r#"
def mk(id: Int64, name: StrView, role: StrView) -> User
  User.new(id:, name:, role:, tag: :admin)
end
"#,
        );
        match &stmts[0].kind {
            StmtKind::Expr(Expr {
                kind: ExprKind::Call { args, .. },
                ..
            }) => {
                assert_eq!(args.len(), 4);
                assert_eq!(args[0].name.as_deref(), Some("id"));
                assert!(matches!(&args[0].value.kind, ExprKind::Ident(s) if s == "id"));
                assert_eq!(args[1].name.as_deref(), Some("name"));
                assert!(matches!(&args[1].value.kind, ExprKind::Ident(s) if s == "name"));
                assert_eq!(args[2].name.as_deref(), Some("role"));
                assert!(matches!(&args[2].value.kind, ExprKind::Ident(s) if s == "role"));
                assert_eq!(args[3].name.as_deref(), Some("tag"));
                assert!(matches!(&args[3].value.kind, ExprKind::Symbol(s) if s == "admin"));
            }
            other => panic!("expected Call, got {other:?}"),
        }
    }

    #[test]
    fn pipeline_operator_desugars_left_associatively_with_low_precedence() {
        let stmts = first_fn_stmts(
            r#"
def pipe(x: Int64) -> Int64
  a = x |> f
  b = x |> f(1, 2)
  c = x |> mod.f(3)
  d = x ?? 0 |> f |> g(4)
  e = x
    |> f
    |> g(5)
  a
end
"#,
        );
        // x |> f -> f(x)
        match &stmts[0].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::Call { callee, args, .. } => {
                    assert!(matches!(&callee.kind, ExprKind::Ident(s) if s == "f"));
                    assert_eq!(args.len(), 1);
                    assert!(matches!(&args[0].value.kind, ExprKind::Ident(s) if s == "x"));
                }
                other => panic!("expected Call, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
        // x |> f(1, 2) -> f(x, 1, 2)
        match &stmts[1].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::Call { args, .. } => {
                    assert_eq!(args.len(), 3);
                    assert!(matches!(&args[0].value.kind, ExprKind::Ident(s) if s == "x"));
                }
                other => panic!("expected Call, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
        // x |> mod.f(3) -> mod.f(x, 3)
        match &stmts[2].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::Call { callee, args, .. } => {
                    assert!(matches!(
                        &callee.kind,
                        ExprKind::FieldAccess { field, .. } if field == "f"
                    ));
                    assert_eq!(args.len(), 2);
                }
                other => panic!("expected Call, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
        // x ?? 0 |> f |> g(4) -> g(f(x ?? 0), 4)
        match &stmts[3].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::Call { callee, args, .. } => {
                    assert!(matches!(&callee.kind, ExprKind::Ident(s) if s == "g"));
                    assert_eq!(args.len(), 2);
                    match &args[0].value.kind {
                        ExprKind::Call {
                            callee: inner_c,
                            args: inner_a,
                            ..
                        } => {
                            assert!(matches!(&inner_c.kind, ExprKind::Ident(s) if s == "f"));
                            assert!(matches!(
                                &inner_a[0].value.kind,
                                ExprKind::Binary {
                                    op: BinOp::Coalesce,
                                    ..
                                }
                            ));
                        }
                        other => panic!("expected inner Call, got {other:?}"),
                    }
                }
                other => panic!("expected outer Call, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
        // Multiline pipeline
        match &stmts[4].kind {
            StmtKind::Assign { value, .. } => {
                assert!(matches!(
                    &value.kind,
                    ExprKind::Call { callee, args, .. }
                        if matches!(&callee.kind, ExprKind::Ident(s) if s == "g") && args.len() == 2
                ));
            }
            other => panic!("expected Assign, got {other:?}"),
        }
    }

    #[test]
    fn postfix_if_and_unless_on_general_stmts_and_control_flow() {
        let stmts = first_fn_stmts(
            r#"
def guards(ok: Bool, ready: Bool) -> Int64
  retries = 0
  retries += 1 if ok
  log.warn("x") unless ready
  return 0 if !ok
  retries
end
"#,
        );
        // retries += 1 if ok -> Expr(If { cond: ok, then_branch: [Assign(AddAssign)] })
        match &stmts[1].kind {
            StmtKind::Expr(Expr {
                kind:
                    ExprKind::If {
                        cond,
                        then_branch,
                        else_branch,
                        ..
                    },
                ..
            }) => {
                assert!(matches!(
                    cond.as_ref(),
                    IfCond::Expr(Expr {
                        kind: ExprKind::Ident(s),
                        ..
                    }) if s == "ok"
                ));
                assert!(matches!(
                    &then_branch[0].kind,
                    StmtKind::Assign {
                        op: AssignOp::AddAssign,
                        ..
                    }
                ));
                assert!(else_branch.is_none());
            }
            other => panic!("expected postfix If stmt, got {other:?}"),
        }
        // log.warn("x") unless ready -> Expr(If { cond: Not(ready), then_branch: [Call] })
        match &stmts[2].kind {
            StmtKind::Expr(Expr {
                kind: ExprKind::If { cond, .. },
                ..
            }) => {
                assert!(matches!(
                    cond.as_ref(),
                    IfCond::Expr(Expr {
                        kind: ExprKind::Unary {
                            op: UnaryOp::Not,
                            ..
                        },
                        ..
                    })
                ));
            }
            other => panic!("expected postfix Unless stmt, got {other:?}"),
        }
        // return 0 if !ok stays StmtKind::Return with PostfixGuard
        assert!(matches!(
            &stmts[3].kind,
            StmtKind::Return {
                guard: Some(PostfixGuard::If(_)),
                ..
            }
        ));
    }

    #[test]
    fn implicit_it_in_blocks_and_nested_shadowing() {
        let stmts = first_fn_stmts(
            r#"
def blocks(xs: Array[Int64])
  a = xs.select { it > 0 }
  b = xs.map do
    it * 2
  end
  c = xs.each { puts "hi" }
  d = xs.map { |x| x + 1 }
  e = outer { xs.select { it > 0 } }
  f = matrix.map { it.select { it > 0 } }
end
"#,
        );
        let block_params = |stmt: &Stmt| -> Vec<String> {
            match &stmt.kind {
                StmtKind::Assign { value, .. } => match &value.kind {
                    ExprKind::Call { block: Some(b), .. } => b.params.clone(),
                    other => panic!("expected Call with block, got {other:?}"),
                },
                other => panic!("expected Assign, got {other:?}"),
            }
        };
        assert_eq!(block_params(&stmts[0]), vec!["it"]);
        assert_eq!(block_params(&stmts[1]), vec!["it"]);
        assert_eq!(block_params(&stmts[2]), Vec::<String>::new());
        assert_eq!(block_params(&stmts[3]), vec!["x"]);
        // outer block does NOT reference unbound `it` because inner block binds it
        assert_eq!(block_params(&stmts[4]), Vec::<String>::new());
        // matrix.map DOES reference unbound `it` via `it.select`
        assert_eq!(block_params(&stmts[5]), vec!["it"]);
    }

    #[test]
    fn symbol_to_proc_desugars_to_block() {
        let stmts = first_fn_stmts(
            r#"
def names(users: Array[User])
  a = users.map(&:name)
  b = users.select(&:active?)
  c = users.each(&:reset!)
end
"#,
        );
        for (idx, expected_field) in [(0, "name"), (1, "active?"), (2, "reset!")] {
            match &stmts[idx].kind {
                StmtKind::Assign { value, .. } => match &value.kind {
                    ExprKind::Call {
                        args,
                        block: Some(blk),
                        ..
                    } => {
                        assert!(args.is_empty());
                        assert_eq!(blk.params, vec!["__it"]);
                        assert!(matches!(
                            &blk.body[0].kind,
                            StmtKind::Expr(Expr {
                                kind: ExprKind::FieldAccess { field, .. },
                                ..
                            }) if field == expected_field
                        ));
                    }
                    other => panic!("expected Call with desugared block, got {other:?}"),
                },
                other => panic!("expected Assign, got {other:?}"),
            }
        }
        // Passing both `&:name` and a trailing block should error
        assert!(parse_str("def f(xs: Array[Int64])\n  xs.map(&:foo) { |x| x }\nend\n").is_err());
    }

    #[test]
    fn inline_where_contracts_desugar_to_fn_contracts() {
        let f = first_fn(
            r#"
verified total def f(bits: Int64 where 0 <= bits <= 8) -> res: Int64 where 0 <= res <= 255
  bits * 2
end
"#,
        );
        assert_eq!(f.contracts.len(), 2);
        assert!(matches!(f.contracts[0].kind, ContractKind::Requires));
        assert!(matches!(f.contracts[1].kind, ContractKind::Ensures));
        // Also works on 1-line `= expr` functions
        let f2 = first_fn(
            "def g(x: Int64 where x >= 0) -> res: Int64 where res >= 0 = x + 1\n",
        );
        assert_eq!(f2.contracts.len(), 2);
    }

    #[test]
    fn in_and_not_in_operators_and_forall_coexist() {
        let stmts = first_fn_stmts(
            r#"
def check(x: Int64, m: Int64) -> Bool
  a = x in 200..299
  b = m in (4, 6, 9, 11)
  c = x not in 200..299
  d = m !in (4, 6, 9, 11)
  a && b && c && d
end
"#,
        );
        assert!(matches!(
            &stmts[0].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::Binary { op: BinOp::In, .. },
                    ..
                },
                ..
            }
        ));
        assert!(matches!(
            &stmts[1].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::Binary { op: BinOp::In, .. },
                    ..
                },
                ..
            }
        ));
        assert!(matches!(
            &stmts[2].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr,
                    },
                    ..
                },
                ..
            } if matches!(&expr.kind, ExprKind::Binary { op: BinOp::In, .. })
        ));
        assert!(matches!(
            &stmts[3].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr,
                    },
                    ..
                },
                ..
            } if matches!(&expr.kind, ExprKind::Binary { op: BinOp::In, .. })
        ));
    }

    #[test]
    fn coalesce_assign_or_do_block_and_parallel_swap() {
        let stmts = first_fn_stmts(
            r#"
def sugar(a: Int64, b: Int64)
  @cache ??= compute()
  port ??= 8080
  user = find(a) or do
    log("missing")
    return
  end
  a, b = b, a
  arr[i], arr[j] = arr[j], arr[i]
end
"#,
        );
        assert!(matches!(
            &stmts[0].kind,
            StmtKind::Assign {
                op: AssignOp::CoalesceAssign,
                ..
            }
        ));
        assert!(matches!(
            &stmts[1].kind,
            StmtKind::Assign {
                op: AssignOp::CoalesceAssign,
                ..
            }
        ));
        assert!(matches!(
            &stmts[2].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::OrControl {
                        fallback: OrFallback::Block(b),
                        ..
                    },
                    ..
                },
                ..
            } if b.len() == 2
        ));
        assert!(matches!(
            &stmts[3].kind,
            StmtKind::Assign {
                target: AssignTarget::Tuple(names),
                value: Expr { kind: ExprKind::Tuple(vs), .. },
                ..
            } if names == &["a", "b"] && vs.len() == 2
        ));
        assert!(matches!(
            &stmts[4].kind,
            StmtKind::Assign {
                target: AssignTarget::Multi(ts),
                value: Expr { kind: ExprKind::Tuple(vs), .. },
                ..
            } if ts.len() == 2 && vs.len() == 2
        ));
    }

    #[test]
    fn struct_update_with_and_contextual_ident() {
        let stmts = first_fn_stmts(
            r#"
def upd(cfg: Config, tls: Bool) -> Config
  with = 42
  c1 = cfg with { port: 443, tls: }
  c2 = c1 with { host: "0.0.0.0" }
  c2
end
"#,
        );
        assert!(matches!(
            &stmts[0].kind,
            StmtKind::Assign {
                target: AssignTarget::Expr(Expr {
                    kind: ExprKind::Ident(n),
                    ..
                }),
                ..
            } if n == "with"
        ));
        match &stmts[1].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::StructUpdate { updates, .. } => {
                    assert_eq!(updates.len(), 2);
                    assert_eq!(updates[0].0, "port");
                    assert_eq!(updates[1].0, "tls");
                    assert!(matches!(&updates[1].1.kind, ExprKind::Ident(s) if s == "tls"));
                }
                other => panic!("expected StructUpdate, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
    }

    #[test]
    fn map_literals_disambiguated_from_blocks() {
        let stmts = first_fn_stmts(
            r#"
def maps(xs: Array[Int64])
  empty = {}
  m = { "k" => "v", "n" => "2" }
  b1 = xs.select { it > 0 }
  b2 = xs.map { |x| { "x" => x } }
  b3 = xs.map { { "x" => it } }
  puts { "a" => 1 }
end
"#,
        );
        assert!(matches!(
            &stmts[0].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::MapLit(e),
                    ..
                },
                ..
            } if e.is_empty()
        ));
        assert!(matches!(
            &stmts[1].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::MapLit(e),
                    ..
                },
                ..
            } if e.len() == 2
        ));
        assert!(matches!(
            &stmts[2].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::Call { block: Some(b), .. },
                    ..
                },
                ..
            } if b.params == ["it"]
        ));
        assert!(matches!(
            &stmts[3].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::Call { block: Some(b), .. },
                    ..
                },
                ..
            } if b.params == ["x"]
                && matches!(
                    &b.body[0].kind,
                    StmtKind::Expr(Expr { kind: ExprKind::MapLit(e), .. }) if e.len() == 1
                )
        ));
        assert!(matches!(
            &stmts[4].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::Call { block: Some(b), .. },
                    ..
                },
                ..
            } if b.params == ["it"]
                && matches!(
                    &b.body[0].kind,
                    StmtKind::Expr(Expr { kind: ExprKind::MapLit(e), .. }) if e.len() == 1
                )
        ));
        assert!(matches!(
            &stmts[5].kind,
            StmtKind::Expr(Expr {
                kind: ExprKind::Call { args, block: None, .. },
                ..
            }) if args.len() == 1 && matches!(&args[0].value.kind, ExprKind::MapLit(e) if e.len() == 1)
        ));
    }

    #[test]
    fn for_in_loops_and_impl_for_coexist_and_yield_forms() {
        let prog = parse_str(
            r#"
impl Enumerable[Int64] for MySeq
  def each
    for i in 0..10
      yield i
    end
    for (k, v) in headers
      yield(k, v)
    end
    for x in arr
      yield if x > 0
      r = yield(x) + 1
    end
  end
end
"#,
        )
        .expect("should parse impl-for, for-in, and yield");
        let im = match &prog.items[0].kind {
            ItemKind::Impl(im) => im,
            other => panic!("expected Impl, got {other:?}"),
        };
        assert!(im.trait_ty.is_some());
        let stmts = match im.methods[0].body.as_ref().unwrap() {
            FnBody::Block(s) => s,
            _ => panic!("expected block"),
        };
        assert_eq!(stmts.len(), 3);
        // 1. for i in 0..10 { yield i }
        match &stmts[0].kind {
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                assert!(matches!(pattern, Pattern::Ident(s) if s == "i"));
                assert!(matches!(iter.kind, ExprKind::Range { .. }));
                assert!(matches!(
                    &body[0].kind,
                    StmtKind::Expr(Expr {
                        kind: ExprKind::Yield(a),
                        ..
                    }) if a.len() == 1
                ));
            }
            other => panic!("expected For, got {other:?}"),
        }
        // 2. for (k, v) in headers { yield(k, v) }
        match &stmts[1].kind {
            StmtKind::For { pattern, body, .. } => {
                assert!(matches!(pattern, Pattern::Tuple(ps) if ps.len() == 2));
                assert!(matches!(
                    &body[0].kind,
                    StmtKind::Expr(Expr {
                        kind: ExprKind::Yield(a),
                        ..
                    }) if a.len() == 2
                ));
            }
            other => panic!("expected For tuple, got {other:?}"),
        }
        // 3. yield if x > 0 and r = yield(x) + 1
        match &stmts[2].kind {
            StmtKind::For { body, .. } => {
                assert!(matches!(
                    &body[0].kind,
                    StmtKind::Expr(Expr {
                        kind: ExprKind::If { then_branch, .. },
                        ..
                    }) if matches!(
                        &then_branch[0].kind,
                        StmtKind::Expr(Expr { kind: ExprKind::Yield(a), .. }) if a.is_empty()
                    )
                ));
                assert!(matches!(
                    &body[1].kind,
                    StmtKind::Assign {
                        value: Expr {
                            kind: ExprKind::Binary {
                                op: BinOp::Add,
                                left,
                                ..
                            },
                            ..
                        },
                        ..
                    } if matches!(&left.kind, ExprKind::Yield(a) if a.len() == 1)
                ));
            }
            other => panic!("expected For, got {other:?}"),
        }
    }

    #[test]
    fn default_parameter_values_and_inline_where_coexist() {
        let f = first_fn(
            r#"
def connect(
  host: StrView,
  port: Int64 where 0 < port <= 65535 = 8080,
  timeout: Int64 = 5000 where timeout >= 0
) -> Int64
  port + timeout
end
"#,
        );
        assert_eq!(f.params.len(), 3);
        assert_eq!(f.contracts.len(), 2);
        match &f.params[0] {
            Param::Regular { name, default, .. } => {
                assert_eq!(name, "host");
                assert!(default.is_none());
            }
            other => panic!("expected Regular, got {other:?}"),
        }
        match &f.params[1] {
            Param::Regular { name, default, .. } => {
                assert_eq!(name, "port");
                assert!(matches!(
                    default,
                    Some(Expr { kind: ExprKind::IntLit(s), .. }) if s == "8080"
                ));
            }
            other => panic!("expected Regular, got {other:?}"),
        }
        match &f.params[2] {
            Param::Regular { name, default, .. } => {
                assert_eq!(name, "timeout");
                assert!(matches!(
                    default,
                    Some(Expr { kind: ExprKind::IntLit(s), .. }) if s == "5000"
                ));
            }
            other => panic!("expected Regular, got {other:?}"),
        }
    }

    #[test]
    fn struct_field_destructuring_disambiguated_from_maps_and_blocks() {
        let stmts = first_fn_stmts(
            r#"
def destr(cfg: Config, u: User)
  { host, port } = cfg
  { host: h, port } = cfg
  User { name, age: a } = u
  m = { "host" => host }
  User { puts it }
end
"#,
        );
        assert!(matches!(
            &stmts[0].kind,
            StmtKind::Assign {
                target: AssignTarget::StructFields(fs),
                op: AssignOp::Assign,
                ..
            } if fs == &[("host".to_string(), "host".to_string()), ("port".to_string(), "port".to_string())]
        ));
        assert!(matches!(
            &stmts[1].kind,
            StmtKind::Assign {
                target: AssignTarget::StructFields(fs),
                ..
            } if fs == &[("host".to_string(), "h".to_string()), ("port".to_string(), "port".to_string())]
        ));
        assert!(matches!(
            &stmts[2].kind,
            StmtKind::Assign {
                target: AssignTarget::StructFields(fs),
                ..
            } if fs == &[("name".to_string(), "name".to_string()), ("age".to_string(), "a".to_string())]
        ));
        assert!(matches!(
            &stmts[3].kind,
            StmtKind::Assign {
                value: Expr { kind: ExprKind::MapLit(e), .. },
                ..
            } if e.len() == 1
        ));
        assert!(matches!(
            &stmts[4].kind,
            StmtKind::Expr(Expr {
                kind: ExprKind::Call { block: Some(b), .. },
                ..
            }) if b.params == ["it"]
        ));
    }

    #[test]
    fn array_spread_and_exclusive_ranges_coexist() {
        let stmts = first_fn_stmts(
            r#"
def spreads(a: Array[Int64], b: Array[Int64], x: Int64)
  c = [...a, x, ...b]
  d = [0...10]
  e = a[...5]
  f = b.map { [...it, 0] }
end
"#,
        );
        match &stmts[0].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::ArrayLit(elems) => {
                    assert_eq!(elems.len(), 3);
                    assert!(matches!(&elems[0].kind, ExprKind::Spread(e) if matches!(&e.kind, ExprKind::Ident(s) if s == "a")));
                    assert!(matches!(&elems[1].kind, ExprKind::Ident(s) if s == "x"));
                    assert!(matches!(&elems[2].kind, ExprKind::Spread(e) if matches!(&e.kind, ExprKind::Ident(s) if s == "b")));
                }
                other => panic!("expected ArrayLit, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
        // `[0...10]` is an array containing a single exclusive Range
        match &stmts[1].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::ArrayLit(elems) => {
                    assert_eq!(elems.len(), 1);
                    assert!(matches!(
                        &elems[0].kind,
                        ExprKind::Range {
                            start: Some(_),
                            end: Some(_),
                            inclusive: false
                        }
                    ));
                }
                other => panic!("expected ArrayLit with Range, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
        // `a[...5]` still parses as prefix exclusive Range index
        match &stmts[2].kind {
            StmtKind::Assign { value, .. } => {
                assert!(matches!(
                    &value.kind,
                    ExprKind::Index { index, .. }
                        if matches!(&index.kind, ExprKind::Range { start: None, end: Some(_), inclusive: false })
                ));
            }
            other => panic!("expected Assign, got {other:?}"),
        }
        // `b.map { [...it, 0] }` detects implicit `it` inside `Spread`
        match &stmts[3].kind {
            StmtKind::Assign { value, .. } => {
                assert!(matches!(
                    &value.kind,
                    ExprKind::Call { block: Some(blk), .. } if blk.params == ["it"]
                ));
            }
            other => panic!("expected Assign, got {other:?}"),
        }
    }

    #[test]
    fn raw_strings_parse_as_string_lit() {
        let stmts = first_fn_stmts(
            r###"
def raw_demo(r: Int64) -> String
  a = r"C:\path\n#{r}"
  b = r#"quote "here" #{r}"#
  c = r + 1
  b
end
"###,
        );
        assert!(matches!(
            &stmts[0].kind,
            StmtKind::Assign {
                value: Expr { kind: ExprKind::StringLit(s), .. },
                ..
            } if s == r"C:\path\n#{r}"
        ));
        assert!(matches!(
            &stmts[1].kind,
            StmtKind::Assign {
                value: Expr { kind: ExprKind::StringLit(s), .. },
                ..
            } if s == r#"quote "here" #{r}"#
        ));
        assert!(matches!(
            &stmts[2].kind,
            StmtKind::Assign {
                value: Expr { kind: ExprKind::Binary { op: BinOp::Add, .. }, .. },
                ..
            }
        ));
    }

    #[test]
    fn generic_param_multi_trait_bounds_are_separate_bounds() {
        let f = first_fn(
            r#"
def uniq[T: Hashable + Equatable](arr: Array[T]) -> Array[T]
  arr
end
"#,
        );
        assert_eq!(f.generics.len(), 1);
        match &f.generics[0] {
            GenericParam::Type { name, bounds, .. } => {
                assert_eq!(name, "T");
                assert_eq!(bounds.len(), 2, "expected 2 separate bounds, got {bounds:?}");
                assert!(matches!(&bounds[0].kind, TypeKind::Named { path, .. } if path == &["Hashable"]));
                assert!(matches!(&bounds[1].kind, TypeKind::Named { path, .. } if path == &["Equatable"]));
            }
            other => panic!("expected GenericParam::Type, got {other:?}"),
        }
    }

    #[test]
    fn bare_return_before_else_elsif_when_and_or_return_guard() {
        let stmts = first_fn_stmts(
            r#"
def early(c: Bool, n: Int64, opt: Option[Int64])
  if c then return else puts("ok") end
  case n
  when 1 then return
  when _ then puts("other")
  end
  _x = opt or return if c
end
"#,
        );
        assert_eq!(stmts.len(), 3);
    }

    #[test]
    fn generic_method_and_module_qualified_calls_and_block_merge() {
        let stmts = first_fn_stmts(
            r#"
def gen(m: Mod)
  a = m.id[Int64](42)
  b = Mod::id[Int64](42)
  c = Mod::Array[UInt8].new()
  d = collect[Int64] { it + 1 }
  e = pair[(Int64, StrView)]((1, "a"))
  _all = (a, b, c, d, e)
end
"#,
        );
        // a = m.id[Int64](42) -> Call with type_args.len() == 1 and args.len() == 1
        match &stmts[0].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::Call {
                    callee,
                    type_args,
                    args,
                    ..
                } => {
                    assert!(matches!(&callee.kind, ExprKind::FieldAccess { field, .. } if field == "id"));
                    assert_eq!(type_args.len(), 1);
                    assert_eq!(args.len(), 1);
                }
                other => panic!("expected generic method Call, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
        // d = collect[Int64] { it + 1 } -> single Call with both type_args and block
        match &stmts[3].kind {
            StmtKind::Assign { value, .. } => match &value.kind {
                ExprKind::Call {
                    type_args,
                    block: Some(_),
                    ..
                } => {
                    assert_eq!(type_args.len(), 1);
                }
                other => panic!("expected generic Call with merged block, got {other:?}"),
            },
            other => panic!("expected Assign, got {other:?}"),
        }
    }

    #[test]
    fn struct_field_named_invariant_and_abstract_contract_methods_and_paren_pattern() {
        let prog = parse_str(
            r#"
struct Check
  invariant: Bool
  invariant @invariant
end

trait Spec
  def a(x: Int64) -> Int64
    requires x > 0
  def b(y: Int64) -> Int64
end

def pat(x: Int64) -> Int64
  match x
  when (y) then y
  end
end
"#,
        )
        .expect("should parse invariant field, abstract contract method, and parenthesized pattern");
        assert_eq!(prog.items.len(), 3);
        match &prog.items[0].kind {
            ItemKind::Struct(s) => {
                assert_eq!(s.fields.len(), 1);
                assert_eq!(s.fields[0].name, "invariant");
                assert_eq!(s.invariants.len(), 1);
            }
            other => panic!("expected Struct, got {other:?}"),
        }
        match &prog.items[1].kind {
            ItemKind::Trait(t) => {
                assert_eq!(t.methods.len(), 2);
                assert!(t.methods[0].body.is_none());
                assert_eq!(t.methods[0].contracts.len(), 1);
                assert!(t.methods[1].body.is_none());
            }
            other => panic!("expected Trait, got {other:?}"),
        }
        match &prog.items[2].kind {
            ItemKind::Fn(f) => {
                let FnBody::Block(stmts) = f.body.as_ref().unwrap() else {
                    panic!("expected block");
                };
                match &stmts[0].kind {
                    StmtKind::Expr(Expr {
                        kind: ExprKind::Match { arms, .. },
                        ..
                    }) => {
                        assert!(
                            matches!(&arms[0].pattern, Pattern::Ident(n) if n == "y"),
                            "expected unwrapped Pattern::Ident, got {:?}",
                            arms[0].pattern
                        );
                    }
                    other => panic!("expected Match, got {other:?}"),
                }
            }
            other => panic!("expected Fn, got {other:?}"),
        }
    }

    #[test]
    fn sum_type_in_type_args_vs_const_expr() {
        let f = first_fn(
            r#"
def f(a: Array[Display + Eq], b: FixedArray[UInt8, N + 1]) -> Int64
  0
end
"#,
        );
        match &f.params[0] {
            Param::Regular { ty, .. } => match &ty.kind {
                TypeKind::Named { args, .. } => {
                    assert!(matches!(
                        &args[0],
                        TypeArg::Type(TypeExpr {
                            kind: TypeKind::Sum(parts),
                            ..
                        }) if parts.len() == 2
                    ));
                }
                other => panic!("expected Named, got {other:?}"),
            },
            other => panic!("expected Regular, got {other:?}"),
        }
        match &f.params[1] {
            Param::Regular { ty, .. } => match &ty.kind {
                TypeKind::Named { args, .. } => {
                    assert!(matches!(&args[1], TypeArg::ConstExpr(_)));
                }
                other => panic!("expected Named, got {other:?}"),
            },
            other => panic!("expected Regular, got {other:?}"),
        }
    }

    #[test]
    fn parses_structured_cfg_attributes_across_items_methods_imports_and_stmts() {
        let src = r#"
module CfgParseTest

#[cfg(unix)]
import std.os.sys

#[cfg(all(os = "linux", arch = "x86_64", not(no_alloc)))]
const MAGIC: Int64 = 42

#[cfg(any(os = "linux", os = "macos"))]
struct PlatformFd
  #[cfg(unix)]
  fd: Int32
  #[cfg(windows)]
  handle: Int64
end

#[cfg(windows)]
extern_spec("ws2_32", link: "ws2_32")
  def closesocket(s: Int64) -> Int32
end

extern_spec("dm_rt")
  def dm_common() -> Int32
  #[cfg(unix)]
  def dm_posix_only() -> Int32
  #[cfg(windows)]
  def dm_win_only() -> Int32
end

impl PlatformFd
  #[cfg(unix)]
  def close_it -> Int32
    @fd
  end

  #[cfg(not(unix))]
  def close_it -> Int32
    0_i32
  end
end

extend Int64
  #[cfg(family = "unix")]
  def plat_tag -> Int64
    1
  end
end

def pick_sep -> StrView
  #[cfg(windows)]
  return "\\"
  #[cfg(not(windows))]
  return "/"
end
"#;
        let prog = parse_str(src).expect("should parse all #[cfg(...)] constructs");
        assert_eq!(prog.directives.len(), 1);
        assert_eq!(prog.directives[0].attrs().len(), 1);
        assert_eq!(
            prog.directives[0].attrs()[0].cfg,
            Some(CfgPredicate::Flag("unix".into()))
        );

        // Const has all(os="linux", arch="x86_64", not(no_alloc))
        assert_eq!(
            prog.items[0].attrs[0].cfg,
            Some(CfgPredicate::All(vec![
                CfgPredicate::KeyValue {
                    key: "os".into(),
                    value: "linux".into()
                },
                CfgPredicate::KeyValue {
                    key: "arch".into(),
                    value: "x86_64".into()
                },
                CfgPredicate::Not(Box::new(CfgPredicate::Flag("no_alloc".into()))),
            ]))
        );

        // extern_spec("dm_rt") has 3 abstract methods with individual #[cfg] attrs
        let dm_rt = prog
            .items
            .iter()
            .find_map(|i| match &i.kind {
                ItemKind::ExternSpec(es) if es.lib_name == "dm_rt" => Some(es),
                _ => None,
            })
            .expect("dm_rt extern_spec");
        assert_eq!(dm_rt.methods.len(), 3);
        assert!(dm_rt.methods[0].attrs.is_empty());
        assert_eq!(
            dm_rt.methods[1].attrs[0].cfg,
            Some(CfgPredicate::Flag("unix".into()))
        );
        assert_eq!(
            dm_rt.methods[2].attrs[0].cfg,
            Some(CfgPredicate::Flag("windows".into()))
        );

        // pick_sep has 2 statements with #[cfg] attrs
        let pick_sep = prog
            .items
            .iter()
            .find_map(|i| match &i.kind {
                ItemKind::Fn(f) if f.name == "pick_sep" => Some(f),
                _ => None,
            })
            .expect("pick_sep");
        let FnBody::Block(stmts) = pick_sep.body.as_ref().unwrap() else {
            panic!("expected block");
        };
        assert_eq!(stmts.len(), 2);
        assert_eq!(
            stmts[0].attrs[0].cfg,
            Some(CfgPredicate::Flag("windows".into()))
        );
        assert_eq!(
            stmts[1].attrs[0].cfg,
            Some(CfgPredicate::Not(Box::new(CfgPredicate::Flag(
                "windows".into()
            ))))
        );
    }

    #[test]
    fn rejects_malformed_cfg_predicates() {
        assert!(parse_str("#[cfg]\ndef f -> Int64\n  1\nend\n").is_err());
        assert!(parse_str("#[cfg()]\ndef f -> Int64\n  1\nend\n").is_err());
        assert!(parse_str("#[cfg(not(unix, windows))]\ndef f -> Int64\n  1\nend\n").is_err());
        assert!(parse_str("#[cfg(os = 123)]\ndef f -> Int64\n  1\nend\n").is_err());
        assert!(parse_str("#[cfg(foo(unix))]\ndef f -> Int64\n  1\nend\n").is_err());
    }

    #[test]
    fn parses_fn_types_lambdas_and_mem_size_of() {
        let src = r#"
module FnAndMemParse

struct Route
  handler: Fn(Int64, Int64) -> Int64
  alt: (Int64) -> Bool
  ffi_cb: FnPtr(RawPtr) -> Int32
  thunk: Fn() -> Int64
end

def apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64
  g = || 42
  h = |a: Int64, b: Int64| -> Int64 do
    s = a + b
    s
  end
  sz = Mem.size_of[Route]()
  al = Mem.align_of[Route]()
  f(x) + g() + h(1, 2) + sz.to_i64 + al.to_i64
end
"#;
        let prog = parse_str(src).expect("should parse Fn types, lambdas, and Mem.size_of[T]()");
        let ItemKind::Struct(st) = &prog.items[0].kind else {
            panic!("expected struct");
        };
        assert!(matches!(&st.fields[0].ty.kind, TypeKind::Fn { params, .. } if params.len() == 2));
        assert!(matches!(&st.fields[1].ty.kind, TypeKind::Fn { params, .. } if params.len() == 1));
        assert!(matches!(&st.fields[2].ty.kind, TypeKind::Fn { params, .. } if params.len() == 1));
        assert!(matches!(&st.fields[3].ty.kind, TypeKind::Fn { params, .. } if params.is_empty()));
    }

    #[test]
    fn parser_review_regressions() {
        // 1. Grouped assignment `(x = 5)` must error rather than silently compiling as `x == 5`
        assert!(parse_str("def f(x: Int64) -> Bool\n  (x = 5)\nend\n").is_err());

        // 2. Uppercase constant indexing `TABLE[0]` and `TABLE[i + 1]` must parse as Index
        let prog = parse_str("def f(i: Int64) -> Int64\n  a = TABLE[0]\n  b = TABLE[i + 1]\n  a + b\nend\n")
            .expect("uppercase indexing should parse");
        let ItemKind::Fn(f) = &prog.items[0].kind else { panic!() };
        let Some(FnBody::Block(stmts)) = &f.body else { panic!() };
        assert!(matches!(
            &stmts[0].kind,
            StmtKind::Assign { value: Expr { kind: ExprKind::Index { .. }, .. }, .. }
        ));
        assert!(matches!(
            &stmts[1].kind,
            StmtKind::Assign { value: Expr { kind: ExprKind::Index { .. }, .. }, .. }
        ));

        // 3. Last abstract trait method with contract and no `end` must not steal trait `end`
        let tprog = parse_str("trait Spec\n  def a(x: Int64) -> Int64\n    requires x > 0\nend\n")
            .expect("last abstract method with contract should parse");
        let ItemKind::Trait(tr) = &tprog.items[0].kind else { panic!() };
        assert_eq!(tr.methods.len(), 1);
        assert!(tr.methods[0].body.is_none());

        // 4. Command calls with `-1` and `[1, 2]`
        let cprog = parse_str("def main -> Int64\n  puts -1\n  puts [1, 2]\n  0\nend\n")
            .expect("puts -1 and puts [1, 2] should parse");
        let ItemKind::Fn(cf) = &cprog.items[0].kind else { panic!() };
        let Some(FnBody::Block(cstmts)) = &cf.body else { panic!() };
        assert!(matches!(&cstmts[0].kind, StmtKind::Expr(Expr { kind: ExprKind::Call { .. }, .. })));
        assert!(matches!(&cstmts[1].kind, StmtKind::Expr(Expr { kind: ExprKind::Call { .. }, .. })));

        // 5. Contextual `trusted` and `forall` as ordinary variables
        parse_str("def f(trusted: Int64, forall: Int64) -> Int64\n  trusted + forall\nend\n")
            .expect("trusted and forall as variable names should parse");

        // 6. Parenthesized and shift const type args
        parse_str("struct Buf\n  a: FixedArray[UInt8, (4 + 4) * 2]\n  b: FixedArray[UInt8, 1 << 4]\nend\n")
            .expect("complex const type args should parse");

        // 7. Module-qualified type args in `Array[mod.Type].new` (Infinibay/Hyperion regression)
        let mprog = parse_str(
            "def f -> Int64\n  a = Array[kvm_abi.KvmCpuidEntry2].new\n  b = Array[vmm.VmConfig].with_capacity(4)\n  c = TABLE[obj.field]\n  0\nend\n",
        )
        .expect("module-qualified Array[mod.Type].new should parse");
        let ItemKind::Fn(mf) = &mprog.items[0].kind else { panic!() };
        let Some(FnBody::Block(mstmts)) = &mf.body else { panic!() };
        // `Array[kvm_abi.KvmCpuidEntry2].new` -> FieldAccess { base: Call { type_args: [Named(["kvm_abi", "KvmCpuidEntry2"])] }, field: "new" }
        assert!(matches!(
            &mstmts[0].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::FieldAccess {
                        base,
                        field,
                        ..
                    },
                    ..
                },
                ..
            } if field == "new" && matches!(&base.kind, ExprKind::Call { type_args, .. } if type_args.len() == 1)
        ));
        // `TABLE[obj.field]` stays Index (all-lowercase field segment)
        assert!(matches!(
            &mstmts[2].kind,
            StmtKind::Assign { value: Expr { kind: ExprKind::Index { .. }, .. }, .. }
        ));

        // 8. `#[repr(C, align(16))]`, `#[multiversion(...)]`, `saturating do`, and `dispatch cpu`
        let hprog = parse_str(
            "#[repr(C, align(16))]\nstruct Tagged\n  ptr: RawPtr\n  gen: UInt64\nend\n\n#[multiversion(\"x86_64:avx2,fma\", \"aarch64:neon\")]\ndef demo(a: UInt8, b: UInt8) -> UInt8\n  s = saturating do\n    a + b\n  end\n  dispatch cpu\n    when x86_64(\"sse4.2\")\n      s\n    when aarch64(\"crc\")\n      s\n    else\n      s\n  end\nend\n",
        )
        .expect("align, multiversion, saturating, and dispatch cpu should parse");
        assert_eq!(attr_explicit_align(&hprog.items[0].attrs), Some(16));
        assert_eq!(hprog.items[1].attrs[0].name, "multiversion");
        assert_eq!(hprog.items[1].attrs[0].args.len(), 2);
    }

    #[test]
    fn regression_61_nesting_depth_guard_and_module_qualified_patterns_and_generics() {
        // #61.1: Must return a clean diagnostic (never stack-overflow) even on a 2 MiB stack.
        let handle = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(|| {
                let cases = [
                    format!("def f -> Int64\n  {}1{}\nend\n", "(".repeat(256), ")".repeat(256)),
                    format!("def f -> Int64\n  x = {}1{}\n  0\nend\n", "[".repeat(200), "]".repeat(200)),
                    format!(
                        "def f -> Int64\n  {}1{}\nend\n",
                        "if true then ".repeat(150),
                        " else 0 end".repeat(150)
                    ),
                    format!(
                        "def f -> Int64\n  {}1\n{}\nend\n",
                        "match 1\nwhen 1 then\n".repeat(150),
                        "when _ then 0\nend\n".repeat(150)
                    ),
                    format!("def f -> Bool\n  {}true\nend\n", "!".repeat(256)),
                    format!(
                        "def f(x: {}Int64{}) -> Int64\n  0\nend\n",
                        "Option[".repeat(200),
                        "]".repeat(200)
                    ),
                    format!(
                        "def f(x: Int64) -> Int64\n  match x\n    when {}v{} then 1\n    when _ then 0\n  end\nend\n",
                        "Some(".repeat(200),
                        ")".repeat(200)
                    ),
                    format!(
                        "def f -> Int64\n{}  0\n{}\nend\n",
                        "while false\n".repeat(150),
                        "end\n".repeat(150)
                    ),
                    format!(
                        "def f -> Int64\n{}  0\n{}\nend\n",
                        "for i in 0..1\n".repeat(150),
                        "end\n".repeat(150)
                    ),
                    format!(
                        "def f -> Int64\n{}  0\n{}\nend\n",
                        "defer do\n".repeat(150),
                        "end\n".repeat(150)
                    ),
                    format!(
                        "def f -> Int64\n{}  0\n{}\nend\n",
                        "proof do\n".repeat(150),
                        "end\n".repeat(150)
                    ),
                ];
                for (i, src) in cases.iter().enumerate() {
                    let err = parse_str(src).expect_err(&format!("case {i} must reject excessive nesting"));
                    assert!(
                        err.iter().any(|d| d.message.contains("maximum nesting depth")),
                        "case {i} expected nesting depth error, got {err:?}"
                    );
                }
            })
            .expect("spawn 2 MiB stack thread");
        handle.join().expect("2 MiB stack thread must not overflow");

        // #61.2: Module-qualified enum variant patterns `base.Mode::Fast` and `base.Mode::Safe(k)`.
        let p = parse_str(
            "def score(m: base.Mode) -> Int64\n  match m\n    when base.Mode::Fast then 10\n    when base.Mode::Safe(k) then 100 + k\n  end\nend\n",
        )
        .expect("module-qualified enum patterns must parse");
        let ItemKind::Fn(f) = &p.items[0].kind else { panic!() };
        let Some(FnBody::Block(stmts)) = &f.body else { panic!() };
        let StmtKind::Expr(Expr { kind: ExprKind::Match { arms, .. }, .. }) = &stmts[0].kind else { panic!() };
        assert!(matches!(&arms[0].pattern, Pattern::Variant { path, args } if path == &["base", "Mode", "Fast"] && args.is_empty()));
        assert!(matches!(&arms[1].pattern, Pattern::Variant { path, args } if path == &["base", "Mode", "Safe"] && args.len() == 1));

        // #61.3: Module-qualified multi-arg generic constructor `mod_types.Pair[mod_types.Entry, mod_types.State].new(...)`.
        let p3 = parse_str(
            "def mk(a: mod_types.Entry, b: mod_types.State)\n  p = mod_types.Pair[mod_types.Entry, mod_types.State].new(first: a, second: b)\n  p\nend\n",
        )
        .expect("module-qualified generic struct constructor must parse");
        let ItemKind::Fn(f3) = &p3.items[0].kind else { panic!() };
        let Some(FnBody::Block(stmts3)) = &f3.body else { panic!() };
        assert!(matches!(
            &stmts3[0].kind,
            StmtKind::Assign {
                value: Expr {
                    kind: ExprKind::Call { callee, args, .. },
                    ..
                },
                ..
            } if args.len() == 2 && matches!(
                &callee.kind,
                ExprKind::FieldAccess { base, field, .. } if field == "new" && matches!(
                    &base.kind,
                    ExprKind::Call { type_args, .. } if type_args.len() == 2
                )
            )
        ));
    }

    #[test]
    fn parses_factory_dsl_method_refs_and_rspec_specs() {
        let src = r#"
module FactoryMockParseSpec

factory User do
  sequence(:id) { |n| n }
  sequence(:email) { |n| "user#{n}@example.com" }
  name   "Alice"
  role   Role::Member
  active true
  tags   []

  transient do
    domain "example.com"
    tag_count 0
  end

  trait :admin do
    role Role::Admin
    name "Admin"
  end

  trait :with_tags do
    after_build do |mut u, ctx|
      i = 0
      while i < ctx.tag_count
        u.tags.push!("tag-#{i}")
        i += 1
      end
    end
  end

  org { Factory.build(Org) }
  after_build { |mut u| u.normalize! }
end

factory :super_admin, User, parent: User do
  role Role::SuperAdmin
  active true
end

describe "VmLifecycle" do
  it "handles mocks and factories" do
    allow(kvm_abi.open_rw).with("/dev/kvm").to_return(-13_i32)
    allow(VirtioBlk#process_queue!).to_return(1_u32)
    allow(PciBus#ecam_read).to_call { |self_bus, addr, len|
      addr == 0xE000_0000_u64 ? 1_u64 : 2_u64
    }
    spy(AhciController#mmio_write!)
    expect_call(AhciController#mmio_write!).with(0xC002_0004_u64, 4_u32, any_arg).once
    expect_no_call(kvm_abi.unlink_path)
    store = mock(BlockStore) do |m|
      m.allow(:sector_size).to_return(512_u64)
      m.expect(:read_sector).with(0_u64).once.and_return(Ok(fake_bytes))
      m.expect(:flush!).never
    end
    u2 = Factory.build(User, :admin, name: "Andres", domain: "infinibay.io")
    u3 = User.factory(:admin, name: "Andres")
    expect(u2.name).to_eq("Andres")
  end
end
"#;
        let prog = parse_str(src).expect("full Factory + Mock + RSpec syntax must parse");
        assert!(matches!(&prog.items[0].kind, ItemKind::Factory(f) if f.name == "User" && f.traits.len() == 2 && f.transients.len() == 2 && f.after_build.len() == 1));
        assert!(matches!(&prog.items[1].kind, ItemKind::Factory(f) if f.name == "super_admin" && f.is_alias && f.target_struct == "User" && f.parent.as_deref() == Some("User")));
        assert!(matches!(&prog.items[2].kind, ItemKind::Fn(f) if f.name == "main"));
    }
}
