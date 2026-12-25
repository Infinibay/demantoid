mod attrs;
mod decls;
mod functions;

use demantoid_ast::*;
use demantoid_lexer::TokenKind;

use crate::parser::Parser;

impl Parser {
    // ==================== Program & Top-Level ====================

    pub(crate) fn parse_program(&mut self) -> Program {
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
                self.errors.push(
                    Diagnostic::new(
                        "cannot mix top-level `describe` spec blocks with an explicit `def main`",
                        sp,
                    )
                    .with_code("P0017")
                    .with_label("top-level `describe` generates its own test entry point")
                    .with_help("remove `def main` or move `describe` specs into a dedicated `*_spec.dm` file"),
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
                            ffi_ownership: None,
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

    pub(crate) fn looks_like_top_level_spec(&self) -> bool {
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

    pub(crate) fn parse_directive(&mut self, attrs: Vec<Attribute>) -> Result<Directive, ()> {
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
        let span = self.peek().span;
        self.errors.push(
            Diagnostic::new("expected module directive", span)
                .with_code("P0018")
                .with_label("unexpected token in directive position")
                .with_help("valid directives are `no_alloc`, `import path.to.mod`, and `using ...`"),
        );
        Err(())
    }


    pub(crate) fn parse_item_with_attrs(&mut self, attrs: Vec<Attribute>) -> Result<Item, ()> {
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
            TokenKind::Ident(kw)
                if matches!(kw.as_str(), "fn" | "function")
                    && matches!(self.peek_at(1).kind, TokenKind::Ident(_)) =>
            {
                let kw = kw.clone();
                let fn_name = match &self.peek_at(1).kind {
                    TokenKind::Ident(n) => n.clone(),
                    _ => "foo".to_string(),
                };
                let span = self.peek().span;
                self.errors.push(
                    Diagnostic::new(
                        format!("Demantoid uses `def`, not `{kw}`, to declare functions"),
                        span,
                    )
                    .with_code("P0003")
                    .with_label(format!("replace `{kw}` with `def`"))
                    .with_help(format!("write `def {fn_name}(...) ... end`"))
                    .with_fix_it(span, "def", format!("replace `{kw}` with `def`")),
                );
                return Err(());
            }
            _ => {
                let found = crate::parser::display_token(self.peek_kind());
                let span = self.peek().span;
                let mut diag = Diagnostic::new(
                    format!("expected top-level declaration, found {found}"),
                    span,
                )
                .with_code("P0007")
                .with_label("expected a top-level item here");
                if let TokenKind::Ident(s) = self.peek_kind() {
                    if s == "class" {
                        diag = diag.with_help("Demantoid uses `struct` and `impl`, not `class`");
                    } else if matches!(s.as_str(), "let" | "var") {
                        diag = diag.with_help("use `const NAME: Type = value` for module constants, or place local variables inside `def`");
                    } else {
                        diag = diag.with_help("valid top-level items: `def`, `struct`, `enum`, `trait`, `impl`, `extend`, `const`, `type`, `extern_spec`, `module`");
                    }
                }
                self.errors.push(diag);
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

    pub(crate) fn looks_like_fn_start_at(&self, idx: usize) -> bool {
        let tok = self
            .tokens
            .get(idx)
            .unwrap_or_else(|| self.tokens.last().unwrap());
        match &tok.kind {
            TokenKind::KwDef | TokenKind::KwPub => true,
            TokenKind::Ident(s)
                if matches!(
                    s.as_str(),
                    "verified"
                        | "total"
                        | "pure"
                        | "spec"
                        | "view"
                        | "trusted"
                        | "gpu"
                        | "kernel"
                        | "async"
                ) =>
            {
                true
            }
            TokenKind::Ident(s) if s == "safe" => matches!(
                self.tokens.get(idx + 1).map(|t| &t.kind),
                Some(TokenKind::KwDef | TokenKind::KwPub)
                    | Some(TokenKind::Ident(_))
            ),
            _ => false,
        }
    }

    pub(crate) fn looks_like_fn_start(&self) -> bool {
        self.looks_like_fn_start_at(self.pos)
    }


    pub(crate) fn parse_module_block(&mut self) -> Result<ModuleBlock, ()> {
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

    pub(crate) fn parse_const(&mut self, is_pub: bool) -> Result<ConstDecl, ()> {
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

    pub(crate) fn parse_type_alias(&mut self, is_pub: bool) -> Result<TypeAliasDecl, ()> {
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
}
