use demantoid_ast::*;
use demantoid_lexer::{Token, TokenKind};

use crate::parser::Parser;

impl Parser {
    pub(crate) fn parse_struct(
        &mut self,
        is_pub: bool,
        is_view: bool,
        is_linear: bool,
    ) -> Result<StructDecl, ()> {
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
                let field_indirect = self.at_ident("indirect")
                    && !matches!(self.peek_at(1).kind, TokenKind::Colon);
                let ind_start = if field_indirect {
                    Some(self.bump().span)
                } else {
                    None
                };
                let (fname, fstart) = self.expect_ident("field name")?;
                let fstart = ind_start.unwrap_or(fstart);
                self.expect(TokenKind::Colon, "`:`")?;
                let mut ty = self.parse_type()?;
                if field_indirect {
                    ty = Self::wrap_type_indirect(ty);
                }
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
            is_linear,
            name,
            generics,
            fields,
            invariants,
        })
    }

    fn wrap_type_indirect(ty: TypeExpr) -> TypeExpr {
        let span = ty.span;
        match ty.kind {
            TypeKind::Indirect(_) => ty,
            TypeKind::Optional(inner) => TypeExpr {
                kind: TypeKind::Optional(Box::new(Self::wrap_type_indirect(*inner))),
                span,
            },
            _ => TypeExpr {
                kind: TypeKind::Indirect(Box::new(ty)),
                span,
            },
        }
    }

    fn wrap_indirect_if_mentions(ty: TypeExpr, target_name: &str) -> TypeExpr {
        let span = ty.span;
        match ty.kind {
            TypeKind::Indirect(_) => ty,
            TypeKind::Optional(inner) => TypeExpr {
                kind: TypeKind::Optional(Box::new(Self::wrap_indirect_if_mentions(*inner, target_name))),
                span,
            },
            TypeKind::Tuple(elems) => TypeExpr {
                kind: TypeKind::Tuple(
                    elems
                        .into_iter()
                        .map(|e| Self::wrap_indirect_if_mentions(e, target_name))
                        .collect(),
                ),
                span,
            },
            TypeKind::Named { ref path, .. } if path.last().is_some_and(|p| p == target_name) => {
                TypeExpr {
                    kind: TypeKind::Indirect(Box::new(ty)),
                    span,
                }
            }
            _ => ty,
        }
    }

    pub(crate) fn parse_enum(&mut self, is_pub: bool, is_indirect: bool) -> Result<EnumDecl, ()> {
        self.expect(TokenKind::KwEnum, "`enum`")?;
        let (name, _) = self.expect_ident("enum name")?;
        let generics = self.parse_opt_generic_params()?;
        self.expect(TokenKind::Eq, "`=`")?;
        self.skip_only_newlines();
        if matches!(self.peek_kind(), TokenKind::Pipe) {
            self.bump();
            self.skip_only_newlines();
        }

        let mut variants = Vec::new();
        loop {
            let vattrs = self.parse_attributes()?;
            let (vname, vstart) = self.expect_ident("enum variant name")?;
            let mut fields = Vec::new();
            let mut vend = vstart;
            if matches!(self.peek_kind(), TokenKind::LParen) {
                self.bump();
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    let mut fty = self.parse_type()?;
                    if is_indirect {
                        fty = Self::wrap_indirect_if_mentions(fty, &name);
                    }
                    fields.push(fty);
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
            let saved_pos = self.pos;
            self.skip_only_newlines();
            if matches!(self.peek_kind(), TokenKind::Pipe) {
                self.bump();
                self.skip_only_newlines();
            } else {
                self.pos = saved_pos;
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

    pub(crate) fn parse_trait(&mut self, is_pub: bool) -> Result<TraitDecl, ()> {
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

    pub(crate) fn parse_impl(&mut self) -> Result<ImplDecl, ()> {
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

    pub(crate) fn parse_delegate(&mut self, attrs: Vec<Attribute>) -> Result<DelegateDecl, ()> {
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
            let span = self.peek().span;
            self.errors.push(
                Diagnostic::new("expected `to:` in `delegate` declaration", span)
                    .with_code("P0014")
                    .with_label("missing `to: @field` target")
                    .with_help("example: `delegate :read, :write, to: @inner`"),
            );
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

    pub(crate) fn parse_extend(&mut self) -> Result<ExtendDecl, ()> {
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

    pub(crate) fn parse_extern_allocator(&mut self) -> Result<ExternAllocator, ()> {
        self.expect(TokenKind::Colon, "`:` before allocator symbol (`:libc`, `:dme`, `:custom`, `:none`)")?;
        let (sym, span) = self.expect_ident_like("allocator name (`libc`, `dme`, `custom`, `none`)")?;
        match sym.as_str() {
            "libc" => Ok(ExternAllocator::Libc),
            "dme" => Ok(ExternAllocator::Dme),
            "none" => Ok(ExternAllocator::None),
            "custom" => {
                let mut free_sym = None;
                if matches!(self.peek_kind(), TokenKind::LParen) {
                    self.bump();
                    self.skip_only_newlines();
                    while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                        if self.at_ident("free") && matches!(self.peek_at(1).kind, TokenKind::Colon) {
                            self.bump();
                            self.bump();
                            match self.peek().clone() {
                                Token { kind: TokenKind::StringLit(s), .. } => {
                                    self.bump();
                                    free_sym = Some(s);
                                }
                                other => {
                                    let found = crate::parser::display_token(&other.kind);
                                    self.errors.push(
                                        Diagnostic::new(
                                            format!("expected destructor symbol string for `free:`, found {found}"),
                                            other.span,
                                        )
                                        .with_code("P0012")
                                        .with_label("expected a quoted C symbol name")
                                        .with_help("example: `allocator: :custom(free: \"sqlite3_free\")`"),
                                    );
                                    return Err(());
                                }
                            }
                        } else if let TokenKind::StringLit(s) = self.peek_kind().clone() {
                            self.bump();
                            free_sym = Some(s);
                        } else {
                            let other = self.peek().clone();
                            let found = crate::parser::display_token(&other.kind);
                            self.errors.push(
                                Diagnostic::new(
                                    format!("expected `free: \"sym\"` or symbol string in `:custom(...)`, found {found}"),
                                    other.span,
                                )
                                .with_code("P0012")
                                .with_label("invalid `:custom(...)` argument")
                                .with_help("example: `allocator: :custom(free: \"my_free\")`"),
                            );
                            return Err(());
                        }
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.bump();
                            self.skip_only_newlines();
                        } else {
                            break;
                        }
                    }
                    self.expect(TokenKind::RParen, "`)` after `:custom(...)`")?;
                }
                Ok(ExternAllocator::Custom { free_sym })
            }
            other => {
                self.errors.push(
                    Diagnostic::new(
                        format!("unknown extern_spec allocator `:{other}`; expected `:libc`, `:dme`, `:custom`, or `:none`"),
                        span,
                    )
                    .with_code("P0012")
                    .with_label("unknown allocator kind")
                    .with_help("valid allocators: `:libc`, `:dme`, `:custom(free: \"sym\")`, `:none`"),
                );
                Err(())
            }
        }
    }

    pub(crate) fn parse_extern_spec(&mut self) -> Result<ExternSpecDecl, ()> {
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
                let found = crate::parser::display_token(&other.kind);
                self.errors.push(
                    Diagnostic::new(
                        format!("expected library name string, found {found}"),
                        other.span,
                    )
                    .with_code("P0012")
                    .with_label("expected a quoted library namespace")
                    .with_help("example: `extern_spec(\"libc\", allocator: :libc)`"),
                );
                return Err(());
            }
        };
        let mut link_lib = None;
        let mut allocator = ExternAllocator::None;
        let mut sandbox = ExternSandbox::None;
        let mut calling_conv = CallingConv::C;
        while matches!(self.peek_kind(), TokenKind::Comma) {
            self.bump();
            self.skip_only_newlines();
            if matches!(self.peek_kind(), TokenKind::RParen) {
                break;
            }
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
                        let found = crate::parser::display_token(&other.kind);
                        self.errors.push(
                            Diagnostic::new(
                                format!("expected link library string, found {found}"),
                                other.span,
                            )
                            .with_code("P0012")
                            .with_label("expected a quoted library name")
                            .with_help("example: `extern_spec(\"sqlite3\", link: \"sqlite3\")`"),
                        );
                        return Err(());
                    }
                }
            } else if self.at_ident("allocator") {
                self.bump();
                self.expect(TokenKind::Colon, "`:` after `allocator`")?;
                allocator = self.parse_extern_allocator()?;
            } else if self.at_ident("sandbox") {
                self.bump();
                self.expect(TokenKind::Colon, "`:` after `sandbox`")?;
                self.expect(TokenKind::Colon, "`:` before sandbox mode (`:none`, `:wasm`, `:process`)")?;
                let (sym, span) = self.expect_ident_like("sandbox mode (`none`, `wasm`, `process`)")?;
                sandbox = match sym.as_str() {
                    "none" => ExternSandbox::None,
                    "wasm" => ExternSandbox::Wasm,
                    "process" => ExternSandbox::Process,
                    other => {
                        self.errors.push(
                            Diagnostic::new(
                                format!("unknown extern_spec sandbox `:{other}`; expected `:none`, `:wasm`, or `:process`"),
                                span,
                            )
                            .with_code("P0012")
                            .with_label("unknown sandbox mode")
                            .with_help("valid sandbox modes: `:none`, `:wasm`, `:process`"),
                        );
                        return Err(());
                    }
                };
            } else if self.at_ident("cc") {
                self.bump();
                self.expect(TokenKind::Colon, "`:` after `cc`")?;
                let (sym, span) = match self.peek().clone() {
                    Token {
                        kind: TokenKind::StringLit(s),
                        span,
                    } => {
                        self.bump();
                        (s, span)
                    }
                    Token {
                        kind: TokenKind::Colon,
                        ..
                    } => {
                        self.bump();
                        self.expect_ident_like("calling convention (`c`, `stdcall`, `system`)")?
                    }
                    _ => self.expect_ident_like("calling convention (`c`, `stdcall`, `system`)")?,
                };
                calling_conv = match sym.to_ascii_lowercase().as_str() {
                    "c" | "cdecl" => CallingConv::C,
                    "stdcall" => CallingConv::Stdcall,
                    "system" => CallingConv::System,
                    other => {
                        self.errors.push(
                            Diagnostic::new(
                                format!("unknown extern_spec calling convention `{other}`; expected `:c`, `:stdcall`, or `:system`"),
                                span,
                            )
                            .with_code("P0012")
                            .with_label("unknown calling convention")
                            .with_help("valid calling conventions: `:c`, `:stdcall`, `:system`"),
                        );
                        return Err(());
                    }
                };
            } else {
                let other = self.peek().clone();
                let found = crate::parser::display_token(&other.kind);
                self.errors.push(
                    Diagnostic::new(
                        format!("unknown extern_spec option {found}; expected `link:`, `allocator:`, `sandbox:`, or `cc:`"),
                        other.span,
                    )
                    .with_code("P0012")
                    .with_label("unknown `extern_spec` option")
                    .with_help("supported options: `link: \"lib\"`, `allocator: :libc | :dme | :custom(...) | :none`, `sandbox: :none | :wasm | :process`, `cc: :c | :stdcall | :system`"),
                );
                return Err(());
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
            allocator,
            sandbox,
            calling_conv,
            methods,
        })
    }

    pub(crate) fn parse_factory(&mut self, is_pub: bool) -> Result<FactoryDecl, ()> {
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
                let span = self.peek().span;
                self.errors.push(
                    Diagnostic::new("expected `parent:` option in `factory` declaration", span)
                        .with_code("P0014")
                        .with_label("unexpected option in `factory` header")
                        .with_help("example: `factory :admin, User, parent: :base do ... end`"),
                );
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

    pub(crate) fn parse_factory_members(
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
                    self.errors.push(
                        Diagnostic::new(
                            "nested `trait` inside a factory trait is not allowed",
                            tstart.merge(tend),
                        )
                        .with_code("P0014")
                        .with_label("factory traits cannot be nested")
                        .with_help("define traits directly at the top level of the `factory` block"),
                    );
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
}
