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

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    errors: Vec<Diagnostic>,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            errors: Vec::new(),
        }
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

        while !self.at_eof() {
            self.skip_newlines();
            if self.at_eof() {
                break;
            }
            if self.at_ident("no_alloc") || self.at_ident("using") || self.at_ident("import") {
                if let Ok(d) = self.parse_directive() {
                    directives.push(d);
                } else {
                    self.sync_to_newline();
                }
            } else if let Ok(item) = self.parse_item() {
                items.push(item);
            } else {
                self.sync_to_newline();
            }
            self.skip_newlines();
        }

        Program {
            module,
            directives,
            items,
        }
    }

    fn parse_directive(&mut self) -> Result<Directive, ()> {
        if self.at_ident("no_alloc") {
            let tok = self.bump();
            return Ok(Directive::NoAlloc(tok.span));
        }
        if self.at_ident("using") {
            let start = self.bump().span;
            let (first, mut end) = self.expect_ident("module path after `using`")?;
            let mut path = vec![first];
            while matches!(self.peek_kind(), TokenKind::ColonColon | TokenKind::Dot) {
                self.bump();
                let (seg, sp) = self.expect_ident("path segment")?;
                path.push(seg);
                end = sp;
            }
            return Ok(Directive::Using {
                path,
                span: start.merge(end),
            });
        }
        if self.at_ident("import") {
            let start = self.bump().span;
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
            if matches!(self.peek_kind(), TokenKind::LParen) {
                self.bump();
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    let (arg, _) = self.expect_ident_like("attribute argument")?;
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
                span: start.merge(end),
            });
            self.skip_newlines();
        }
        Ok(attrs)
    }

    fn parse_item(&mut self) -> Result<Item, ()> {
        let attrs = self.parse_attributes()?;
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

    fn looks_like_fn_start(&self) -> bool {
        match self.peek_kind() {
            TokenKind::KwDef | TokenKind::KwPub => true,
            TokenKind::Ident(s)
                if matches!(
                    s.as_str(),
                    "verified" | "total" | "pure" | "spec" | "view" | "trusted"
                ) =>
            {
                true
            }
            _ => false,
        }
    }

    fn parse_module_block(&mut self) -> Result<ModuleBlock, ()> {
        self.expect(TokenKind::KwModule, "`module`")?;
        let (name, _) = self.expect_ident("module name")?;
        self.skip_newlines();
        let mut directives = Vec::new();
        let mut items = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof) {
            if self.at_ident("no_alloc") || self.at_ident("using") || self.at_ident("import") {
                directives.push(self.parse_directive()?);
            } else {
                items.push(self.parse_item()?);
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
            if self.at_ident("invariant") {
                self.bump();
                invariants.push(self.parse_expr()?);
            } else {
                let (fname, fstart) = self.expect_ident("field name")?;
                self.expect(TokenKind::Colon, "`:`")?;
                let ty = self.parse_type()?;
                let span = fstart.merge(ty.span);
                fields.push(FieldDecl {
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
            variants.push(EnumVariant {
                name: vname,
                fields,
                span: vstart.merge(vend),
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
            methods.push(self.parse_fn(true)?);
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
            if self.at_ident("delegate") {
                delegates.push(self.parse_delegate()?);
            } else {
                methods.push(self.parse_fn(false)?);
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

    fn parse_delegate(&mut self) -> Result<DelegateDecl, ()> {
        let start = self.bump().span; // `delegate`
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
            methods.push(self.parse_fn(false)?);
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
            methods.push(self.parse_fn(true)?);
            self.skip_newlines();
        }
        self.expect(TokenKind::KwEnd, "`end` for extern_spec")?;
        Ok(ExternSpecDecl {
            lib_name,
            link_lib,
            methods,
        })
    }

    // ==================== Functions & Contracts ====================

    fn parse_fn(&mut self, allow_abstract: bool) -> Result<FnDecl, ()> {
        let start = self.peek().span;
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
        if matches!(self.peek_kind(), TokenKind::LParen) {
            self.bump();
            self.skip_only_newlines();
            while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                params.push(self.parse_param()?);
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
            if matches!(self.peek_kind(), TokenKind::Ident(_))
                && matches!(self.peek_at(1).kind, TokenKind::Colon)
            {
                let (binding, _) = self.expect_ident("return binding")?;
                self.bump(); // `:`
                let ty = self.parse_type()?;
                Some(ReturnSpec {
                    binding: Some(binding),
                    ty,
                })
            } else {
                let ty = self.parse_type()?;
                Some(ReturnSpec { binding: None, ty })
            }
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
                modifiers,
                name,
                generics,
                params,
                ret,
                extern_alias,
                contracts: Vec::new(),
                body: Some(FnBody::Expr(expr)),
                span,
            });
        }

        self.skip_newlines();

        // Inside `trait` or `extern_spec`: abstract signature without `end` if next token starts
        // another member or closes the enclosing block.
        if allow_abstract
            && !self.at_contract_clause()
            && (matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::Eof)
                || self.looks_like_fn_start())
        {
            let end = self.tokens[self.pos.saturating_sub(1)].span;
            return Ok(FnDecl {
                modifiers,
                name,
                generics,
                params,
                ret,
                extern_alias,
                contracts: Vec::new(),
                body: None,
                span: start.merge(end),
            });
        }

        let contracts = self.parse_contract_clauses()?;

        if allow_abstract && matches!(self.peek_kind(), TokenKind::KwEnd) {
            let end = self.bump().span;
            return Ok(FnDecl {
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
                        }
                    } else {
                        let _ = self.parse_expr()?;
                    }
                } else if let TokenKind::StringLit(s) = self.peek_kind().clone() {
                    self.bump();
                    reason = s;
                } else {
                    let _ = self.parse_expr()?;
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

    fn parse_param(&mut self) -> Result<Param, ()> {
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
        let span = start.merge(ty.span);
        Ok(Param::Regular {
            mode,
            name,
            ty,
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
                    bounds.push(self.parse_type()?);
                    while matches!(self.peek_kind(), TokenKind::Plus) {
                        self.bump();
                        bounds.push(self.parse_type()?);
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

    fn parse_type(&mut self) -> Result<TypeExpr, ()> {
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
            TypeExpr {
                kind: TypeKind::Tuple(elems),
                span: start.merge(end),
            }
        } else {
            let (first, mut end) = self.expect_ident("type name")?;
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

    fn parse_type_arg(&mut self) -> Result<TypeArg, ()> {
        // Const expressions like `256` or `BLOCK_SIZE * CAPACITY`
        let is_const_expr = matches!(self.peek_kind(), TokenKind::IntLit(_))
            || (matches!(self.peek_kind(), TokenKind::Ident(_))
                && matches!(
                    self.peek_at(1).kind,
                    TokenKind::Star | TokenKind::Plus | TokenKind::Minus | TokenKind::Slash
                ));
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
        while !matches!(
            self.peek_kind(),
            TokenKind::KwEnd
                | TokenKind::KwElse
                | TokenKind::KwElsif
                | TokenKind::KwWhen
                | TokenKind::RBrace
                | TokenKind::Eof
        ) {
            stmts.push(self.parse_stmt()?);
            self.skip_newlines();
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ()> {
        let start = self.peek().span;

        // `return [expr] [if|unless cond]`
        if matches!(self.peek_kind(), TokenKind::KwReturn) {
            self.bump();
            let value = if self.at_term()
                || matches!(
                    self.peek_kind(),
                    TokenKind::KwIf | TokenKind::KwUnless | TokenKind::KwEnd | TokenKind::RBrace
                ) {
                None
            } else {
                Some(self.parse_expr()?)
            };
            let guard = self.parse_opt_postfix_guard()?;
            let end = self.tokens[self.pos.saturating_sub(1)].span;
            return Ok(Stmt {
                kind: StmtKind::Return { value, guard },
                span: start.merge(end),
            });
        }

        // `break [if|unless cond]`
        if matches!(self.peek_kind(), TokenKind::KwBreak) {
            self.bump();
            let guard = self.parse_opt_postfix_guard()?;
            let end = self.tokens[self.pos.saturating_sub(1)].span;
            return Ok(Stmt {
                kind: StmtKind::Break { guard },
                span: start.merge(end),
            });
        }

        // `next [if|unless cond]`
        if matches!(self.peek_kind(), TokenKind::KwNext) {
            self.bump();
            let guard = self.parse_opt_postfix_guard()?;
            let end = self.tokens[self.pos.saturating_sub(1)].span;
            return Ok(Stmt {
                kind: StmtKind::Next { guard },
                span: start.merge(end),
            });
        }

        // `while cond [invariant/decreases...] body end`
        if matches!(self.peek_kind(), TokenKind::KwWhile) {
            self.bump();
            let cond = self.parse_expr()?;
            self.skip_newlines();
            let contracts = self.parse_contract_clauses()?;
            let body = self.parse_block_until_end()?;
            let end = self.expect(TokenKind::KwEnd, "`end` for while")?.span;
            return Ok(Stmt {
                kind: StmtKind::While {
                    cond,
                    contracts,
                    body,
                },
                span: start.merge(end),
            });
        }

        // `defer { ... }` or `defer do ... end`
        if self.at_ident("defer")
            && matches!(self.peek_at(1).kind, TokenKind::LBrace | TokenKind::KwDo)
        {
            self.bump();
            let (body, end) = self.parse_braced_or_do_body()?;
            return Ok(Stmt {
                kind: StmtKind::Defer(body),
                span: start.merge(end),
            });
        }

        // `proof { ... }` or `proof do ... end`
        if self.at_ident("proof")
            && matches!(self.peek_at(1).kind, TokenKind::LBrace | TokenKind::KwDo)
        {
            self.bump();
            let (body, end) = self.parse_braced_or_do_body()?;
            return Ok(Stmt {
                kind: StmtKind::Proof(body),
                span: start.merge(end),
            });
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
            let value = self.parse_expr()?;
            let span = start.merge(value.span);
            return Ok(Stmt {
                kind: StmtKind::TypedLet { name, ty, value },
                span,
            });
        }

        // Tuple destructuring assignment: `a, b = expr`
        if matches!(self.peek_kind(), TokenKind::Ident(_))
            && matches!(self.peek_at(1).kind, TokenKind::Comma)
        {
            let saved = self.pos;
            if let Some((names, value)) = self.try_parse_tuple_assign()? {
                let span = start.merge(value.span);
                return Ok(Stmt {
                    kind: StmtKind::Assign {
                        target: AssignTarget::Tuple(names),
                        op: AssignOp::Assign,
                        value,
                    },
                    span,
                });
            }
            self.pos = saved;
        }

        // Expression or assignment statement
        let mut expr = self.parse_expr()?;

        // Ruby-style command call without parens at statement level: `puts "Hola"` / `print x`
        if let ExprKind::Ident(ref name) = expr.kind {
            if matches!(name.as_str(), "puts" | "print" | "eputs" | "assert")
                && matches!(
                    self.peek_kind(),
                    TokenKind::StringLit(_)
                        | TokenKind::StringStart(_)
                        | TokenKind::IntLit(_)
                        | TokenKind::FloatLit(_)
                        | TokenKind::CharLit(_)
                        | TokenKind::KwTrue
                        | TokenKind::KwFalse
                        | TokenKind::FieldRef(_)
                        | TokenKind::Ident(_)
                        | TokenKind::LParen
                )
            {
                let arg = self.parse_expr()?;
                let span = expr.span.merge(arg.span);
                expr = Expr {
                    kind: ExprKind::Call {
                        callee: Box::new(expr),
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
            }
        }

        let assign_op = match self.peek_kind() {
            TokenKind::Eq => Some(AssignOp::Assign),
            TokenKind::PlusEq => Some(AssignOp::AddAssign),
            TokenKind::MinusEq => Some(AssignOp::SubAssign),
            TokenKind::StarEq => Some(AssignOp::MulAssign),
            TokenKind::SlashEq => Some(AssignOp::DivAssign),
            _ => None,
        };

        if let Some(op) = assign_op {
            self.bump();
            self.skip_only_newlines();
            let value = self.parse_expr()?;
            let span = start.merge(value.span);
            return Ok(Stmt {
                kind: StmtKind::Assign {
                    target: AssignTarget::Expr(expr),
                    op,
                    value,
                },
                span,
            });
        }

        let span = expr.span;
        Ok(Stmt {
            kind: StmtKind::Expr(expr),
            span,
        })
    }

    fn try_parse_tuple_assign(&mut self) -> Result<Option<(Vec<String>, Expr)>, ()> {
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
        if names.len() >= 2 && matches!(self.peek_kind(), TokenKind::Eq) {
            self.bump();
            self.skip_only_newlines();
            let value = self.parse_expr()?;
            Ok(Some((names, value)))
        } else {
            Ok(None)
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
        let mut expr = self.parse_prec(1)?;
        if matches!(self.peek_kind(), TokenKind::KwOr) {
            self.bump();
            let fallback = match self.peek_kind() {
                TokenKind::KwReturn => {
                    self.bump();
                    let val = if self.at_term()
                        || matches!(self.peek_kind(), TokenKind::KwEnd | TokenKind::RBrace)
                    {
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
                _ => OrFallback::Expr(Box::new(self.parse_expr()?)),
            };
            let end = self.tokens[self.pos.saturating_sub(1)].span;
            let span = expr.span.merge(end);
            expr = Expr {
                kind: ExprKind::OrControl {
                    expr: Box::new(expr),
                    fallback,
                },
                span,
            };
        }
        Ok(expr)
    }

    fn infix_bp(kind: &TokenKind) -> Option<(u8, u8)> {
        let bp = match kind {
            TokenKind::Implies => (2, 1),     // right-assoc
            TokenKind::QuestionQ => (4, 3),   // right-assoc
            TokenKind::PipePipe => (5, 6),
            TokenKind::AmpAmp => (7, 8),
            TokenKind::EqEq
            | TokenKind::BangEq
            | TokenKind::Lt
            | TokenKind::Le
            | TokenKind::Gt
            | TokenKind::Ge => (9, 10),
            TokenKind::DotDot | TokenKind::DotDotDot => (11, 12),
            TokenKind::Pipe => (13, 14),
            TokenKind::Caret => (15, 16),
            TokenKind::Amp => (17, 18),
            TokenKind::Shl | TokenKind::Shr => (19, 20),
            TokenKind::Plus | TokenKind::Minus => (21, 22),
            TokenKind::Star | TokenKind::Slash | TokenKind::Percent => (23, 24),
            _ => return None,
        };
        Some(bp)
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
        let mut lhs = self.parse_prefix()?;

        loop {
            let kind = self.peek_kind().clone();
            let Some((l_bp, r_bp)) = Self::infix_bp(&kind) else {
                break;
            };
            if l_bp < min_bp {
                break;
            }

            // Ranges (`..` and `...`), including half-open `14..`
            if matches!(kind, TokenKind::DotDot | TokenKind::DotDotDot) {
                let op_tok = self.bump();
                let inclusive = matches!(kind, TokenKind::DotDot);
                let end = if matches!(
                    self.peek_kind(),
                    TokenKind::RBracket
                        | TokenKind::RParen
                        | TokenKind::Comma
                        | TokenKind::Colon
                        | TokenKind::Newline
                        | TokenKind::Semi
                        | TokenKind::KwEnd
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
            TokenKind::DotDot | TokenKind::DotDotDot => {
                let inclusive = matches!(self.bump().kind, TokenKind::DotDot);
                let end = self.parse_prec(12)?;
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
            TokenKind::Pipe => self.parse_lambda(),
            TokenKind::Ident(s) if s == "forall" => self.parse_forall(),
            _ => self.parse_postfix(),
        }
    }

    fn parse_lambda(&mut self) -> Result<Expr, ()> {
        let start = self.expect(TokenKind::Pipe, "`|`")?.span;
        let mut params = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::Pipe | TokenKind::Eof) {
            let (p, _) = self.expect_ident("lambda parameter")?;
            params.push(p);
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(TokenKind::Pipe, "`|`")?;
        let body = self.parse_expr()?;
        let span = start.merge(body.span);
        Ok(Expr {
            kind: ExprKind::Lambda {
                params,
                body: Box::new(body),
            },
            span,
        })
    }

    fn parse_forall(&mut self) -> Result<Expr, ()> {
        let start = self.bump().span; // `forall`
        let (var, _) = self.expect_ident("quantifier variable")?;
        if !self.at_ident("in") {
            self.error_here("expected `in` after `forall` variable");
            return Err(());
        }
        self.bump();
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
        let mut expr = self.parse_primary()?;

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
                    let (args, end) = self.parse_call_args()?;
                    let block = self.parse_opt_trailing_block()?;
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
                    // or lowercase generic call like `identity[Int64](42)`.
                    let is_type_inst = matches!(
                        &expr.kind,
                        ExprKind::Ident(name) if name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    ) || (matches!(&expr.kind, ExprKind::Ident(_))
                        && self.looks_like_fn_type_args());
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
                TokenKind::KwDo | TokenKind::LBrace => {
                    let block = self.parse_trailing_block()?;
                    let span = expr.span.merge(block.span);
                    expr = Expr {
                        kind: ExprKind::Call {
                            callee: Box::new(expr),
                            type_args: Vec::new(),
                            args: Vec::new(),
                            block: Some(block),
                        },
                        span,
                    };
                }
                _ => break,
            }
        }

        Ok(expr)
    }

    fn looks_like_fn_type_args(&self) -> bool {
        if !matches!(self.peek_kind(), TokenKind::LBracket) {
            return false;
        }
        let first_inside = match &self.peek_at(1).kind {
            TokenKind::Ident(s) => s.chars().next().is_some_and(|c| c.is_ascii_uppercase()),
            _ => false,
        };
        if !first_inside {
            return false;
        }
        let mut depth = 0usize;
        let mut idx = self.pos;
        while idx < self.tokens.len() {
            match self.tokens[idx].kind {
                TokenKind::LBracket => depth += 1,
                TokenKind::RBracket => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return matches!(
                            self.tokens.get(idx + 1).map(|t| &t.kind),
                            Some(TokenKind::LParen)
                        );
                    }
                }
                TokenKind::Eof | TokenKind::Newline | TokenKind::Semi => return false,
                _ => {}
            }
            idx += 1;
        }
        false
    }

    fn parse_call_args(&mut self) -> Result<(Vec<Arg>, Span), ()> {
        self.expect(TokenKind::LParen, "`(`")?;
        self.skip_only_newlines();
        let mut args = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
            let astart = self.peek().span;
            let (name, value) = if self.peek().as_ident_like().is_some()
                && matches!(self.peek_at(1).kind, TokenKind::Colon)
            {
                let (k, _) = self.expect_ident_like("argument name")?;
                self.bump(); // `:`
                self.skip_only_newlines();
                let v = self.parse_expr()?;
                (Some(k), v)
            } else {
                let v = self.parse_expr()?;
                (None, v)
            };
            let span = astart.merge(value.span);
            args.push(Arg { name, value, span });
            self.skip_only_newlines();
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                self.skip_only_newlines();
            } else {
                break;
            }
        }
        let end = self.expect(TokenKind::RParen, "`)`")?.span;
        Ok((args, end))
    }

    fn parse_opt_trailing_block(&mut self) -> Result<Option<Block>, ()> {
        if matches!(self.peek_kind(), TokenKind::KwDo | TokenKind::LBrace) {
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
        if matches!(self.peek_kind(), TokenKind::Pipe) {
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
            TokenKind::Ident(ref s) if s == "trusted" => {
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
            TokenKind::LParen => {
                self.bump();
                self.skip_only_newlines();
                if matches!(self.peek_kind(), TokenKind::RParen) {
                    let end = self.bump().span;
                    return Ok(Expr {
                        kind: ExprKind::Tuple(Vec::new()),
                        span: tok.span.merge(end),
                    });
                }
                let first = self.parse_expr()?;
                // Allow grouped assignment like `(@updated_at = Clock.now)`
                if matches!(self.peek_kind(), TokenKind::Eq) {
                    self.bump();
                    let rhs = self.parse_expr()?;
                    let end = self.expect(TokenKind::RParen, "`)`")?.span;
                    let span = tok.span.merge(end);
                    return Ok(Expr {
                        kind: ExprKind::Binary {
                            op: BinOp::Eq,
                            left: Box::new(first),
                            right: Box::new(rhs),
                        },
                        span,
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
                        span: tok.span.merge(end),
                    })
                } else {
                    let end = self.expect(TokenKind::RParen, "`)`")?.span;
                    Ok(Expr {
                        kind: first.kind,
                        span: tok.span.merge(end),
                    })
                }
            }
            TokenKind::LBracket => {
                self.bump();
                self.skip_only_newlines();
                let mut elems = Vec::new();
                while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
                    elems.push(self.parse_expr()?);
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
                    span: tok.span.merge(end),
                })
            }
            TokenKind::KwIf => self.parse_if_expr(),
            TokenKind::KwMatch => self.parse_match_expr(),
            _ => {
                self.error(
                    format!("expected expression, found {:?}", tok.kind),
                    tok.span,
                );
                Err(())
            }
        }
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
        let start = self.expect(TokenKind::KwMatch, "`match`")?.span;
        let scrutinee = self.parse_expr()?;
        self.skip_newlines();

        let mut arms = Vec::new();
        while matches!(self.peek_kind(), TokenKind::KwWhen) {
            let astart = self.bump().span;
            let pattern = self.parse_pattern()?;
            if matches!(self.peek_kind(), TokenKind::KwThen) {
                self.bump();
            }
            let body = self.parse_block_until_end()?;
            let aend = self.tokens[self.pos.saturating_sub(1)].span;
            arms.push(MatchArm {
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

    fn parse_pattern(&mut self) -> Result<Pattern, ()> {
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
                ..
            } => {
                self.bump();
                let mut path = vec![first];
                while matches!(self.peek_kind(), TokenKind::ColonColon) {
                    self.bump();
                    let (seg, _) = self.expect_ident("pattern segment")?;
                    path.push(seg);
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
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    elems.push(self.parse_pattern()?);
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect(TokenKind::RParen, "`)`")?;
                Ok(Pattern::Tuple(elems))
            }
            _ => Ok(Pattern::Literal(self.parse_primary()?)),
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

        assert_eq!(entries.len(), 6, "expected 6 .dm example files");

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
def check(x: Str?) -> Bool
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
def greet(name: Str, count: Int64) -> String
  "Hola #{name.take_graphemes(10)} (#{count + 1})"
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
}
