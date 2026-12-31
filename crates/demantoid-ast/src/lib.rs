pub mod cfg;
pub mod derive;
pub mod dm_meta;
pub use cfg::{
    attrs_active, filter_cfg, filter_cfg_owned, host_arch_str, normalize_arch, CfgContext,
    CfgPredicate, TargetOs,
};
pub use derive::expand_derives;

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub fn merge(self, other: Span) -> Span {
        Span {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Severity {
    #[default]
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixIt {
    pub span: Span,
    pub replacement: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub message: String,
    pub span: Span,
    pub file: Option<std::path::PathBuf>,
    pub severity: Severity,
    pub code: Option<String>,
    pub label: Option<String>,
    pub secondary_labels: Vec<(Span, String)>,
    pub notes: Vec<String>,
    pub helps: Vec<String>,
    pub fix_its: Vec<FixIt>,
}

impl Diagnostic {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span,
            file: None,
            severity: Severity::Error,
            code: None,
            label: None,
            secondary_labels: Vec::new(),
            notes: Vec::new(),
            helps: Vec::new(),
            fix_its: Vec::new(),
        }
    }

    pub fn warning(message: impl Into<String>, span: Span) -> Self {
        Self::new(message, span).with_severity(Severity::Warning)
    }

    pub fn with_severity(mut self, severity: Severity) -> Self {
        self.severity = severity;
        self
    }

    pub fn is_warning(&self) -> bool {
        self.severity == Severity::Warning
    }

    pub fn with_file(mut self, file: impl Into<std::path::PathBuf>) -> Self {
        if self.file.is_none() {
            self.file = Some(file.into());
        }
        self
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn with_secondary_label(mut self, span: Span, label: impl Into<String>) -> Self {
        self.secondary_labels.push((span, label.into()));
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.helps.push(help.into());
        self
    }

    pub fn with_fix_it(
        mut self,
        span: Span,
        replacement: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        self.fix_its.push(FixIt {
            span,
            replacement: replacement.into(),
            message: message.into(),
        });
        self
    }

    fn locate_span(span: Span, source: &str) -> (usize, usize, &str, usize) {
        let mut line = 1usize;
        let mut col = 1usize;
        let mut line_start = 0usize;
        let target = span.start.min(source.len());

        for (idx, ch) in source.char_indices() {
            if idx >= target {
                break;
            }
            if ch == '\n' {
                line += 1;
                col = 1;
                line_start = idx + 1;
            } else {
                col += 1;
            }
        }

        let line_end = source[line_start..]
            .find('\n')
            .map(|o| line_start + o)
            .unwrap_or(source.len());
        let snippet = source[line_start..line_end].trim_end_matches('\r');
        let end_clamped = span.end.min(line_end).max(target);
        let width = if source.is_char_boundary(target) && source.is_char_boundary(end_clamped) {
            source[target..end_clamped].chars().count().max(1)
        } else {
            span.end.saturating_sub(span.start).max(1)
        };
        let snippet_chars = snippet.chars().count();
        let clamped_w = width.min(snippet_chars.saturating_sub(col.saturating_sub(1)).max(1));
        (line, col, snippet, clamped_w)
    }

    pub fn render(&self, filename: &str, source: &str) -> String {
        self.render_colored(filename, source, false)
    }

    pub fn render_colored(&self, filename: &str, source: &str, use_color: bool) -> String {
        use std::fmt::Write as _;

        let (line, col, snippet, width) = Self::locate_span(self.span, source);
        let sec_locs: Vec<(usize, usize, &str, usize, &str)> = self
            .secondary_labels
            .iter()
            .map(|(sp, lbl)| {
                let (sl, sc, ssnip, sw) = Self::locate_span(*sp, source);
                (sl, sc, ssnip, sw, lbl.as_str())
            })
            .collect();

        let max_line = sec_locs.iter().map(|(l, ..)| *l).fold(line, usize::max);
        let gutter = max_line.to_string().len().max(2);
        let pad = " ".repeat(gutter);

        let (sev_word, sev_c, bold, blue, cyan, green, rst) = if use_color {
            let sc = match self.severity {
                Severity::Error => "\x1b[1;31m",
                Severity::Warning => "\x1b[1;33m",
            };
            (
                match self.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                },
                sc,
                "\x1b[1m",
                "\x1b[1;34m",
                "\x1b[1;36m",
                "\x1b[1;32m",
                "\x1b[0m",
            )
        } else {
            (
                match self.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                },
                "",
                "",
                "",
                "",
                "",
                "",
            )
        };

        let mut out = String::new();
        match &self.code {
            Some(c) => writeln!(out, "{sev_c}{sev_word}[{c}]{rst}{bold}: {}{rst}", self.message).unwrap(),
            None => writeln!(out, "{sev_c}{sev_word}{rst}{bold}: {}{rst}", self.message).unwrap(),
        }
        writeln!(out, "{pad}{blue}-->{rst} {filename}:{line}:{col}").unwrap();
        writeln!(out, "{pad} {blue}|{rst}").unwrap();

        let caret_pad = " ".repeat(col.saturating_sub(1));
        let carets = "^".repeat(width);
        writeln!(out, "{blue}{line:>gutter$} |{rst} {snippet}").unwrap();
        match &self.label {
            Some(lbl) if !lbl.is_empty() => {
                write!(out, "{pad} {blue}|{rst} {caret_pad}{sev_c}{carets} {lbl}{rst}").unwrap();
            }
            _ => {
                write!(out, "{pad} {blue}|{rst} {caret_pad}{sev_c}{carets}{rst}").unwrap();
            }
        }

        for (sl, sc, ssnip, sw, slbl) in &sec_locs {
            let spad = " ".repeat(sc.saturating_sub(1));
            let dashes = "-".repeat(*sw);
            if *sl != line {
                write!(out, "\n{blue}...{rst}").unwrap();
                write!(out, "\n{blue}{sl:>gutter$} |{rst} {ssnip}").unwrap();
            }
            if slbl.is_empty() {
                write!(out, "\n{pad} {blue}|{rst} {spad}{blue}{dashes}{rst}").unwrap();
            } else {
                write!(out, "\n{pad} {blue}|{rst} {spad}{blue}{dashes} {slbl}{rst}").unwrap();
            }
        }

        if !self.notes.is_empty() || !self.helps.is_empty() {
            write!(out, "\n{pad} {blue}|{rst}").unwrap();
            for n in &self.notes {
                write!(out, "\n{pad} {cyan}= note:{rst} {n}").unwrap();
            }
            for h in &self.helps {
                write!(out, "\n{pad} {green}= help:{rst} {h}").unwrap();
            }
        }
        out
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}..{})", self.message, self.span.start, self.span.end)
    }
}

#[derive(Debug, Clone)]
pub struct Program {
    pub module: Option<String>,
    pub directives: Vec<Directive>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone)]
pub enum Directive {
    NoAlloc {
        attrs: Vec<Attribute>,
        span: Span,
    },
    Freestanding {
        attrs: Vec<Attribute>,
        span: Span,
    },
    Using {
        attrs: Vec<Attribute>,
        path: Vec<String>,
        span: Span,
    },
    Import {
        attrs: Vec<Attribute>,
        path: Vec<String>,
        alias: Option<String>,
        span: Span,
    },
}

impl Directive {
    pub fn attrs(&self) -> &[Attribute] {
        match self {
            Directive::NoAlloc { attrs, .. }
            | Directive::Freestanding { attrs, .. }
            | Directive::Using { attrs, .. }
            | Directive::Import { attrs, .. } => attrs,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Attribute {
    pub name: String,
    pub args: Vec<String>,
    pub cfg: Option<CfgPredicate>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub attrs: Vec<Attribute>,
    pub kind: ItemKind,
    pub span: Span,
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum ItemKind {
    Module(ModuleBlock),
    Const(ConstDecl),
    Static(StaticDecl),
    GlobalAsm(GlobalAsmDecl),
    TypeAlias(TypeAliasDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    Trait(TraitDecl),
    Impl(ImplDecl),
    Extend(ExtendDecl),
    ExternSpec(ExternSpecDecl),
    Factory(FactoryDecl),
    Fn(FnDecl),
}

#[derive(Debug, Clone)]
pub struct ModuleBlock {
    pub name: String,
    pub directives: Vec<Directive>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone)]
pub struct ConstDecl {
    pub is_pub: bool,
    pub name: String,
    pub ty: TypeExpr,
    pub value: Expr,
}

#[derive(Debug, Clone)]
pub struct StaticDecl {
    pub is_pub: bool,
    pub is_mut: bool,
    pub name: String,
    pub ty: TypeExpr,
    pub value: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct GlobalAsmDecl {
    pub template: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct InlineAsmExpr {
    pub template: String,
    pub operands: Vec<AsmOperand>,
    pub clobbers: Vec<String>,
    pub att_syntax: bool,
    pub volatile: bool,
}

#[derive(Debug, Clone)]
pub enum AsmOperand {
    In {
        name: String,
        reg: String,
        expr: Expr,
    },
    Out {
        name: String,
        reg: String,
        ty: TypeExpr,
    },
}

#[derive(Debug, Clone)]
pub struct TypeAliasDecl {
    pub is_pub: bool,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub target: TypeExpr,
    pub refinement: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct StructDecl {
    pub is_pub: bool,
    pub is_view: bool,
    pub is_linear: bool,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub fields: Vec<FieldDecl>,
    pub invariants: Vec<Expr>,
}

#[derive(Debug, Clone)]
pub struct FieldDecl {
    pub attrs: Vec<Attribute>,
    pub name: String,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct EnumDecl {
    pub is_pub: bool,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub variants: Vec<EnumVariant>,
}

#[derive(Debug, Clone)]
pub struct EnumVariant {
    pub attrs: Vec<Attribute>,
    pub name: String,
    pub fields: Vec<TypeExpr>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TraitDecl {
    pub is_pub: bool,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub alias_target: Option<TypeExpr>,
    pub methods: Vec<FnDecl>,
}

#[derive(Debug, Clone)]
pub struct ImplDecl {
    pub generics: Vec<GenericParam>,
    pub trait_ty: Option<TypeExpr>,
    pub target_ty: TypeExpr,
    pub via: Option<ImplVia>,
    pub delegates: Vec<DelegateDecl>,
    pub methods: Vec<FnDecl>,
}

#[derive(Debug, Clone)]
pub enum ImplVia {
    Field(String),
    Variants,
}

#[derive(Debug, Clone)]
pub struct DelegateDecl {
    pub attrs: Vec<Attribute>,
    pub methods: Vec<String>,
    pub target_field: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ExtendDecl {
    pub target_ty: TypeExpr,
    pub methods: Vec<FnDecl>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ExternAllocator {
    #[default]
    None,
    Libc,
    Dme,
    Custom { free_sym: Option<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExternSandbox {
    #[default]
    None,
    Wasm,
    Process,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FfiParamOwnership {
    Borrows,
    BorrowsMut,
    Consumes { allocator: Option<ExternAllocator> },
    OutOwned {
        non_null: bool,
        on_cond: Option<String>,
        nullable: bool,
        destructor: Option<String>,
    },
    OutStatic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FfiReturnOwnership {
    ReturnsOwned {
        allocator: Option<ExternAllocator>,
        destructor: Option<String>,
        nullable: bool,
    },
    BorrowsFrom { param: String },
    BorrowsStatic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CallingConv {
    /// Default C calling convention (`ccc` in LLVM).
    #[default]
    C,
    /// Windows x86 `__stdcall` (`x86_stdcallcc` on `i686-pc-windows-*`, default `ccc` elsewhere).
    Stdcall,
    /// Platform system ABI (`x86_stdcallcc` on `i686-pc-windows-*`, Win64 `ccc` on `x86_64-pc-windows-*`, `ccc` elsewhere).
    System,
}

#[derive(Debug, Clone)]
pub struct ExternSpecDecl {
    pub lib_name: String,
    pub link_lib: Option<String>,
    pub allocator: ExternAllocator,
    pub sandbox: ExternSandbox,
    pub calling_conv: CallingConv,
    pub methods: Vec<FnDecl>,
}

#[derive(Debug, Clone)]
pub struct FactoryDecl {
    pub is_pub: bool,
    pub name: String,
    pub is_alias: bool,
    pub target_struct: String,
    pub parent: Option<String>,
    pub fields: Vec<FactoryFieldDecl>,
    pub transients: Vec<FactoryTransientDecl>,
    pub traits: Vec<FactoryTraitDecl>,
    pub after_build: Vec<Block>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct FactoryFieldDecl {
    pub name: String,
    pub kind: FactoryFieldKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum FactoryFieldKind {
    Expr(Expr),
    LazyBlock(Block),
    Sequence(Block),
}

#[derive(Debug, Clone)]
pub struct FactoryTransientDecl {
    pub name: String,
    pub default: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct FactoryTraitDecl {
    pub name: String,
    pub fields: Vec<FactoryFieldDecl>,
    pub transients: Vec<FactoryTransientDecl>,
    pub after_build: Vec<Block>,
    pub span: Span,
}

#[derive(Debug, Clone, Default)]
pub struct FnModifiers {
    pub is_pub: bool,
    pub is_safe: bool,
    pub is_verified: bool,
    pub is_total: bool,
    pub is_pure: bool,
    pub is_spec: bool,
    pub is_view: bool,
    pub is_gpu: bool,
    pub is_gpu_kernel: bool,
    pub is_async: bool,
    pub trusted_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FnDecl {
    pub attrs: Vec<Attribute>,
    pub modifiers: FnModifiers,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub params: Vec<Param>,
    pub ret: Option<ReturnSpec>,
    pub extern_alias: Option<String>,
    pub contracts: Vec<ContractClause>,
    pub body: Option<FnBody>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum FnBody {
    Expr(Expr),
    Block(Vec<Stmt>),
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum Param {
    Regular {
        mode: ParamMode,
        ffi_ownership: Option<FfiParamOwnership>,
        name: String,
        ty: TypeExpr,
        default: Option<Expr>,
        span: Span,
    },
    Uses {
        items: Vec<UsesItem>,
        span: Span,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamMode {
    Borrow,
    Mut,
    Take,
    Using,
}

#[derive(Debug, Clone)]
pub struct UsesItem {
    pub is_mut: bool,
    pub field: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ReturnSpec {
    pub binding: Option<String>,
    pub ffi_ownership: Option<FfiReturnOwnership>,
    pub ty: TypeExpr,
}

#[derive(Debug, Clone)]
pub enum ContractKind {
    Requires,
    Ensures,
    Invariant,
    Decreases,
}

#[derive(Debug, Clone)]
pub struct ContractClause {
    pub kind: ContractKind,
    pub expr: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum GenericParam {
    Type {
        name: String,
        bounds: Vec<TypeExpr>,
        span: Span,
    },
    Const {
        name: String,
        ty: TypeExpr,
        span: Span,
    },
}

#[derive(Debug, Clone)]
pub struct TypeExpr {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum TypeKind {
    Named {
        path: Vec<String>,
        args: Vec<TypeArg>,
    },
    Tuple(Vec<TypeExpr>),
    Optional(Box<TypeExpr>),
    Indirect(Box<TypeExpr>),
    Any(Box<TypeExpr>),
    Mut(Box<TypeExpr>),
    Sum(Vec<TypeExpr>),
    Fn {
        params: Vec<TypeExpr>,
        ret: Box<TypeExpr>,
    },
}

#[derive(Debug, Clone)]
pub enum TypeArg {
    Type(TypeExpr),
    ConstExpr(Expr),
}

#[derive(Debug, Clone)]
pub struct Stmt {
    pub attrs: Vec<Attribute>,
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum StmtKind {
    Expr(Expr),
    TypedLet {
        name: String,
        ty: TypeExpr,
        value: Expr,
    },
    Assign {
        target: AssignTarget,
        op: AssignOp,
        value: Expr,
    },
    Return {
        value: Option<Expr>,
        guard: Option<PostfixGuard>,
    },
    Break {
        guard: Option<PostfixGuard>,
    },
    Next {
        guard: Option<PostfixGuard>,
    },
    While {
        cond: Expr,
        contracts: Vec<ContractClause>,
        body: Vec<Stmt>,
    },
    For {
        pattern: Pattern,
        iter: Expr,
        body: Vec<Stmt>,
    },
    Defer(Vec<Stmt>),
    Proof(Vec<Stmt>),
}

#[derive(Debug, Clone)]
pub enum AssignTarget {
    Expr(Expr),
    Tuple(Vec<String>),
    Multi(Vec<Expr>),
    StructFields(Vec<(String, String)>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
    CoalesceAssign,
}

#[derive(Debug, Clone)]
pub enum PostfixGuard {
    If(Expr),
    Unless(Expr),
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    IntLit(String),
    FloatLit(String),
    CharLit(char),
    BoolLit(bool),
    Nil,
    StringLit(String),
    InterpolatedString(Vec<StringPart>),
    Symbol(String),
    Ident(String),
    FieldRef(String),
    InlineAsm(InlineAsmExpr),
    ArrayLit(Vec<Expr>),
    Tuple(Vec<Expr>),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Range {
        start: Option<Box<Expr>>,
        end: Option<Box<Expr>>,
        inclusive: bool,
    },
    Path {
        base: Box<Expr>,
        member: String,
    },
    FieldAccess {
        base: Box<Expr>,
        field: String,
        safe_nav: bool,
    },
    MethodRef {
        receiver: Box<Expr>,
        method: String,
    },
    Call {
        callee: Box<Expr>,
        type_args: Vec<TypeArg>,
        args: Vec<Arg>,
        block: Option<Block>,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    If {
        cond: Box<IfCond>,
        then_branch: Vec<Stmt>,
        elsifs: Vec<(IfCond, Vec<Stmt>)>,
        else_branch: Option<Vec<Stmt>>,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    OrControl {
        expr: Box<Expr>,
        fallback: OrFallback,
    },
    Lambda {
        params: Vec<String>,
        param_types: Vec<Option<TypeExpr>>,
        ret_ty: Option<TypeExpr>,
        body: Box<Expr>,
        block_body: Option<Vec<Stmt>>,
    },
    TrustedBlock {
        reason: Option<String>,
        body: Vec<Stmt>,
    },
    SaturatingBlock {
        body: Vec<Stmt>,
    },
    FastMathBlock {
        body: Vec<Stmt>,
    },
    DispatchCpu {
        arms: Vec<CpuDispatchArm>,
        fallback: Vec<Stmt>,
    },
    DispatchGpu {
        arms: Vec<GpuDispatchArm>,
        fallback: Vec<Stmt>,
    },
    Forall {
        var: String,
        domain: Box<Expr>,
        body: Box<Expr>,
    },
    StructUpdate {
        base: Box<Expr>,
        updates: Vec<(String, Expr)>,
    },
    MapLit(Vec<(Expr, Expr)>),
    Yield(Vec<Expr>),
    Spread(Box<Expr>),
}

#[derive(Debug, Clone)]
pub struct CpuDispatchArm {
    pub arch: String,
    pub features: Vec<String>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct GpuDispatchArm {
    pub capabilities: Vec<String>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum StringPart {
    Literal(String),
    Expr(Expr),
}

#[derive(Debug, Clone)]
pub struct Arg {
    pub name: Option<String>,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub params: Vec<String>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum IfCond {
    Expr(Expr),
    Binding { pattern: Pattern, value: Expr },
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub attrs: Vec<Attribute>,
    pub pattern: Pattern,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Wildcard,
    Ident(String),
    Tuple(Vec<Pattern>),
    Variant {
        path: Vec<String>,
        args: Vec<Pattern>,
    },
    Literal(Expr),
    Or(Vec<Pattern>),
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
    },
}

#[derive(Debug, Clone)]
pub enum OrFallback {
    Return(Option<Box<Expr>>),
    Next,
    Break,
    Expr(Box<Expr>),
    Block(Vec<Stmt>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Not,
    Neg,
    Try,
    Take,
    Mut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Implies,
    Coalesce,
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    BitOr,
    BitXor,
    BitAnd,
    Shl,
    Shr,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Debug, Default)]
pub struct ProgramSummary {
    pub module: Option<String>,
    pub no_alloc: bool,
    pub freestanding: bool,
    pub structs: usize,
    pub view_structs: usize,
    pub enums: usize,
    pub traits: usize,
    pub impls: usize,
    pub fns: usize,
    pub verified_fns: usize,
    pub total_fns: usize,
    pub trusted_fns: usize,
    pub contracts: usize,
}

impl Program {
    pub fn summarize(&self) -> ProgramSummary {
        let mut s = ProgramSummary {
            module: self.module.clone(),
            ..Default::default()
        };
        for d in &self.directives {
            match d {
                Directive::NoAlloc { .. } => s.no_alloc = true,
                Directive::Freestanding { .. } => {
                    s.freestanding = true;
                    s.no_alloc = true;
                }
                _ => {}
            }
        }
        Self::count_items(&self.items, &mut s);
        s
    }

    fn count_fn(f: &FnDecl, s: &mut ProgramSummary) {
        s.fns += 1;
        if f.modifiers.is_verified {
            s.verified_fns += 1;
        }
        if f.modifiers.is_total {
            s.total_fns += 1;
        }
        if f.modifiers.trusted_reason.is_some() {
            s.trusted_fns += 1;
        }
        s.contracts += f.contracts.len();
    }

    fn count_items(items: &[Item], s: &mut ProgramSummary) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => {
                    for d in &m.directives {
                        match d {
                            Directive::NoAlloc { .. } => s.no_alloc = true,
                            Directive::Freestanding { .. } => {
                                s.freestanding = true;
                                s.no_alloc = true;
                            }
                            _ => {}
                        }
                    }
                    Self::count_items(&m.items, s);
                }
                ItemKind::Struct(st) => {
                    if st.is_view {
                        s.view_structs += 1;
                    } else {
                        s.structs += 1;
                    }
                    s.contracts += st.invariants.len();
                }
                ItemKind::Enum(_) => s.enums += 1,
                ItemKind::Trait(t) => {
                    s.traits += 1;
                    for m in &t.methods {
                        Self::count_fn(m, s);
                    }
                }
                ItemKind::Impl(im) => {
                    s.impls += 1;
                    for m in &im.methods {
                        Self::count_fn(m, s);
                    }
                }
                ItemKind::Extend(ex) => {
                    for m in &ex.methods {
                        Self::count_fn(m, s);
                    }
                }
                ItemKind::ExternSpec(es) => {
                    for m in &es.methods {
                        Self::count_fn(m, s);
                    }
                }
                ItemKind::Fn(f) => Self::count_fn(f, s),
                ItemKind::Factory(_)
                | ItemKind::Const(_)
                | ItemKind::Static(_)
                | ItemKind::GlobalAsm(_)
                | ItemKind::TypeAlias(_) => {}
            }
        }
    }
}

/// Extracts an explicit calling convention from `#[extern_c(stdcall|system)]`
/// or `#[export("...", cc: "stdcall"|"system")]`.
pub fn attr_calling_conv(attrs: &[Attribute]) -> Option<CallingConv> {
    for attr in attrs {
        match attr.name.as_str() {
            "extern_c" => {
                for arg in &attr.args {
                    let norm = arg.trim().to_ascii_lowercase();
                    let val = norm.strip_prefix("cc:").unwrap_or(norm.as_str());
                    match val {
                        "stdcall" => return Some(CallingConv::Stdcall),
                        "system" => return Some(CallingConv::System),
                        "c" | "cdecl" => return Some(CallingConv::C),
                        _ => {}
                    }
                }
            }
            "export" => {
                for arg in &attr.args {
                    let norm = arg.trim().to_ascii_lowercase();
                    if let Some(val) = norm.strip_prefix("cc:") {
                        match val {
                            "stdcall" => return Some(CallingConv::Stdcall),
                            "system" => return Some(CallingConv::System),
                            "c" | "cdecl" => return Some(CallingConv::C),
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
    None
}

/// Extracts an explicit power-of-two alignment from `#[repr(C, align(N))]` or `#[align(N)]`.
pub fn attr_explicit_align(attrs: &[Attribute]) -> Option<usize> {
    for attr in attrs {
        if attr.name == "align" {
            if let Some(arg) = attr.args.first() {
                if let Ok(n) = arg.trim().parse::<usize>() {
                    if n.is_power_of_two() && n <= 65_536 {
                        return Some(n);
                    }
                }
            }
        } else if attr.name == "repr" {
            for arg in &attr.args {
                let t = arg.trim();
                if let Some(inner) = t.strip_prefix("align(").and_then(|s| s.strip_suffix(')')) {
                    if let Ok(n) = inner.trim().parse::<usize>() {
                        if n.is_power_of_two() && n <= 65_536 {
                            return Some(n);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Canonical runtime CPU feature bitmask position (matches `crates/demantoid-rt/src/cpu.rs`).
pub fn cpu_feature_bit(arch: &str, feat: &str) -> Option<u64> {
    let arch_norm = match arch.trim().to_ascii_lowercase().as_str() {
        "x86_64" | "x86-64" | "amd64" => "x86_64",
        "aarch64" | "arm64" => "aarch64",
        _ => return None,
    };
    let f = feat.trim().to_ascii_lowercase();
    match (arch_norm, f.as_str()) {
        ("x86_64", "sse2") => Some(1 << 0),
        ("x86_64", "ssse3") => Some(1 << 1),
        ("x86_64", "sse4.1" | "sse41") => Some(1 << 2),
        ("x86_64", "sse4.2" | "sse42") => Some(1 << 3),
        ("x86_64", "popcnt") => Some(1 << 4),
        ("x86_64", "avx") => Some(1 << 5),
        ("x86_64", "avx2") => Some(1 << 6),
        ("x86_64", "fma") => Some(1 << 7),
        ("x86_64", "bmi1" | "bmi") => Some(1 << 8),
        ("x86_64", "bmi2") => Some(1 << 9),
        ("x86_64", "adx") => Some(1 << 10),
        ("x86_64", "aes") => Some(1 << 11),
        ("x86_64", "pclmulqdq" | "pclmul") => Some(1 << 12),
        ("x86_64", "sha" | "sha-ni") => Some(1 << 13),
        ("x86_64", "cx16" | "cmpxchg16b") => Some(1 << 14),
        ("x86_64", "f16c") => Some(1 << 15),
        ("x86_64", "avx512f") => Some(1 << 16),
        ("x86_64", "avx512bw") => Some(1 << 17),
        ("x86_64", "avx512vl") => Some(1 << 18),
        ("x86_64", "avx512vnni") => Some(1 << 19),
        ("x86_64", "avx512bf16") => Some(1 << 20),
        ("aarch64", "neon") => Some(1 << 32),
        ("aarch64", "crc" | "crc32") => Some(1 << 33),
        ("aarch64", "aes") => Some(1 << 34),
        ("aarch64", "pmull") => Some(1 << 35),
        ("aarch64", "sha2") => Some(1 << 36),
        ("aarch64", "sha3") => Some(1 << 37),
        ("aarch64", "lse") => Some(1 << 38),
        ("aarch64", "dotprod") => Some(1 << 39),
        ("aarch64", "fp16" | "fullfp16") => Some(1 << 40),
        ("aarch64", "bf16") => Some(1 << 41),
        ("aarch64", "sve") => Some(1 << 42),
        ("aarch64", "sve2") => Some(1 << 43),
        _ => None,
    }
}

/// Maps a Demantoid CPU feature name to the exact LLVM `"target-features"` token (with `+`).
pub fn cpu_feature_llvm_token(arch: &str, feat: &str) -> Option<&'static str> {
    let arch_norm = match arch.trim().to_ascii_lowercase().as_str() {
        "x86_64" | "x86-64" | "amd64" => "x86_64",
        "aarch64" | "arm64" => "aarch64",
        _ => return None,
    };
    let f = feat.trim().to_ascii_lowercase();
    match (arch_norm, f.as_str()) {
        ("x86_64", "-mmx") => Some("-mmx"),
        ("x86_64", "-sse") => Some("-sse"),
        ("x86_64", "-sse2") => Some("-sse2"),
        ("x86_64", "-avx") => Some("-avx"),
        ("x86_64", "sse2") => Some("+sse2"),
        ("x86_64", "ssse3") => Some("+ssse3"),
        ("x86_64", "sse4.1" | "sse41") => Some("+sse4.1"),
        ("x86_64", "sse4.2" | "sse42") => Some("+sse4.2,+crc32"),
        ("x86_64", "popcnt") => Some("+popcnt"),
        ("x86_64", "avx") => Some("+avx"),
        ("x86_64", "avx2") => Some("+avx2,+ssse3"),
        ("x86_64", "fma") => Some("+fma"),
        ("x86_64", "bmi1" | "bmi") => Some("+bmi"),
        ("x86_64", "bmi2") => Some("+bmi2"),
        ("x86_64", "adx") => Some("+adx"),
        ("x86_64", "aes") => Some("+aes"),
        ("x86_64", "pclmulqdq" | "pclmul") => Some("+pclmul"),
        ("x86_64", "sha" | "sha-ni") => Some("+sha"),
        ("x86_64", "cx16" | "cmpxchg16b") => Some("+cx16"),
        ("x86_64", "f16c") => Some("+f16c"),
        ("x86_64", "avx512f") => Some("+avx512f"),
        ("x86_64", "avx512bw") => Some("+avx512bw"),
        ("x86_64", "avx512vl") => Some("+avx512vl"),
        ("x86_64", "avx512vnni") => Some("+avx512vnni"),
        ("x86_64", "avx512bf16") => Some("+avx512bf16"),
        ("aarch64", "neon") => Some("+neon"),
        ("aarch64", "crc" | "crc32") => Some("+crc"),
        ("aarch64", "aes") => Some("+aes"),
        ("aarch64", "pmull") => Some("+aes"),
        ("aarch64", "sha2") => Some("+sha2"),
        ("aarch64", "sha3") => Some("+sha3"),
        ("aarch64", "lse") => Some("+lse"),
        ("aarch64", "dotprod") => Some("+dotprod"),
        ("aarch64", "fp16" | "fullfp16") => Some("+fullfp16"),
        ("aarch64", "bf16") => Some("+bf16"),
        ("aarch64", "sve") => Some("+sve"),
        ("aarch64", "sve2") => Some("+sve2"),
        _ => None,
    }
}

/// Canonical vendor-neutral GPU capability bitmask position (matches `crates/demantoid-rt/src/gpu.rs`).
///
/// Strictly hardware-capability based — never exposes vendor names (`cuda`/`rocm`/`intel`).
pub fn gpu_capability_bit(cap: &str) -> Option<u64> {
    let c = cap.trim().to_ascii_lowercase();
    match c.as_str() {
        "f16" | "fp16" | "float16" => Some(1 << 0),
        "bf16" | "bfloat16" => Some(1 << 1),
        "fp8" | "f8" | "f8e4m3" | "f8e5m2" => Some(1 << 2),
        "fp4" | "f4" | "f4e2m1" => Some(1 << 3),
        "f64" | "fp64" | "float64" => Some(1 << 4),
        "matrix_f16" | "matrix_fp16" => Some(1 << 5),
        "matrix_bf16" => Some(1 << 6),
        "matrix_fp8" => Some(1 << 7),
        "matrix_fp4" => Some(1 << 8),
        "subgroup" | "subgroup_shuffle" | "subgroup_reduce" => Some(1 << 9),
        "async_copy" => Some(1 << 10),
        "graph" | "graph_capture" => Some(1 << 11),
        "gpu" | "hardware_gpu" => Some(1 << 12),
        "shared_mem" | "shared" => Some(1 << 13),
        "atomics_f32" | "atomic_f32" => Some(1 << 14),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_render_handles_utf8_and_crlf() {
        let src = "x = \"héllo\"\r\ny = 1\r\n";
        let start = src.find("\"héllo\"").unwrap();
        let end = start + "\"héllo\"".len();
        let diag = Diagnostic::new("bad string", Span::new(start, end));
        let rendered = diag.render("test.dm", src);
        // `"héllo"` has 7 Unicode characters (8 UTF-8 bytes); carets should match char count
        assert!(rendered.contains("^^^^^^^"), "rendered:\n{rendered}");
        assert!(!rendered.contains("^^^^^^^^"), "rendered:\n{rendered}");
        assert!(!rendered.contains('\r'), "rendered should strip CR:\n{rendered}");
    }

    #[test]
    fn diagnostic_render_supports_code_label_notes_and_helps() {
        let src = "def f\n  invariant energia > 0_u64\nend\n";
        let start = src.find("invariant").unwrap();
        let end = start + "invariant energia > 0_u64".len();
        let diag = Diagnostic::new("loop invariant `energia > 0` may fail", Span::new(start, end))
            .with_code("V0002")
            .with_label("not preserved after loop body")
            .with_note("counterexample: energia = 10")
            .with_help("strengthen the loop condition");
        let rendered = diag.render("file.dm", src);
        assert!(rendered.contains("error[V0002]: loop invariant `energia > 0` may fail"), "{rendered}");
        assert!(rendered.contains("--> file.dm:2:3"), "{rendered}");
        assert!(rendered.contains("^^^^^^^^^^^^^^^^^^^^^^^^^ not preserved after loop body"), "{rendered}");
        assert!(rendered.contains("= note: counterexample: energia = 10"), "{rendered}");
        assert!(rendered.contains("= help: strengthen the loop condition"), "{rendered}");

        // Warning + secondary label + FixIt + ANSI color
        let warn = Diagnostic::warning("redundant `mut` on local variable", Span::new(0, 3))
            .with_code("W0001")
            .with_label("remove `mut`")
            .with_secondary_label(Span::new(start, end), "declared here")
            .with_fix_it(Span::new(0, 4), "", "remove redundant `mut`");
        assert!(warn.is_warning());
        assert_eq!(warn.fix_its.len(), 1);
        let plain = warn.render("file.dm", src);
        assert!(plain.contains("warning[W0001]: redundant `mut` on local variable"), "{plain}");
        assert!(plain.contains("--- declared here"), "{plain}");
        assert!(!plain.contains("\x1b["), "plain render must not emit ANSI: {plain}");
        let colored = warn.render_colored("file.dm", src, true);
        assert!(colored.contains("\x1b[1;33mwarning[W0001]\x1b[0m"), "{colored}");
    }

    #[test]
    fn summarize_detects_no_alloc_inside_module_block() {
        let prog = Program {
            module: None,
            directives: Vec::new(),
            items: vec![Item {
                attrs: Vec::new(),
                kind: ItemKind::Module(ModuleBlock {
                    name: "Kernel".into(),
                    directives: vec![Directive::NoAlloc {
                        attrs: Vec::new(),
                        span: Span::new(0, 8),
                    }],
                    items: Vec::new(),
                }),
                span: Span::new(0, 20),
            }],
        };
        assert!(prog.summarize().no_alloc);
    }
}
