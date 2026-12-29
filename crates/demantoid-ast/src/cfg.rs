use std::fmt;

use crate::{
    Attribute, Block, Directive, Expr, ExprKind, FactoryFieldKind, FnBody, FnDecl, IfCond, Item,
    ItemKind, Param, Program, Stmt, StmtKind, TypeArg,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetOs {
    Linux,
    Macos,
    Windows,
    Wasi,
    Freebsd,
    Unknown,
}

impl Default for TargetOs {
    fn default() -> Self {
        Self::host()
    }
}

impl fmt::Display for TargetOs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TargetOs {
    pub fn host() -> Self {
        if cfg!(target_os = "linux") {
            Self::Linux
        } else if cfg!(target_os = "macos") {
            Self::Macos
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "wasi") {
            Self::Wasi
        } else if cfg!(target_os = "freebsd") {
            Self::Freebsd
        } else {
            Self::Unknown
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "linux" => Some(Self::Linux),
            "macos" | "darwin" | "osx" => Some(Self::Macos),
            "windows" | "win32" | "win64" => Some(Self::Windows),
            "wasi" => Some(Self::Wasi),
            "freebsd" => Some(Self::Freebsd),
            "unknown" | "none" => Some(Self::Unknown),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Macos => "macos",
            Self::Windows => "windows",
            Self::Wasi => "wasi",
            Self::Freebsd => "freebsd",
            Self::Unknown => "unknown",
        }
    }

    pub fn family(self) -> &'static str {
        match self {
            Self::Linux | Self::Macos | Self::Freebsd => "unix",
            Self::Windows => "windows",
            Self::Wasi => "wasm",
            Self::Unknown => "unknown",
        }
    }

    pub fn is_unix(self) -> bool {
        matches!(self, Self::Linux | Self::Macos | Self::Freebsd)
    }

    pub fn is_windows(self) -> bool {
        matches!(self, Self::Windows)
    }

    pub fn is_wasm(self) -> bool {
        matches!(self, Self::Wasi)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CfgPredicate {
    /// `os = "linux"`, `family = "unix"`, `arch = "x86_64"` (also accepts `target_os`, `target_family`, `target_arch`)
    KeyValue { key: String, value: String },
    /// Bare flag / shorthand: `unix`, `windows`, `linux`, `macos`, `freebsd`, `wasi`, `wasm`, `no_alloc`
    Flag(String),
    /// `all(p1, p2, ...)`
    All(Vec<CfgPredicate>),
    /// `any(p1, p2, ...)`
    Any(Vec<CfgPredicate>),
    /// `not(p)`
    Not(Box<CfgPredicate>),
}

pub fn normalize_arch(s: &str) -> String {
    match s.trim().to_ascii_lowercase().as_str() {
        "x86_64" | "x86-64" | "amd64" => "x86_64".to_string(),
        "x86" | "i686" | "i386" => "x86".to_string(),
        "arm64" | "aarch64" => "aarch64".to_string(),
        "arm32" | "arm" | "armv7" => "arm32".to_string(),
        "riscv64" | "rv64" => "riscv64".to_string(),
        "wasm32" | "wasm" => "wasm32".to_string(),
        "wasm64" => "wasm64".to_string(),
        other => other.to_string(),
    }
}

pub fn host_arch_str() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else if cfg!(target_arch = "x86") {
        "x86"
    } else if cfg!(target_arch = "arm") {
        "arm32"
    } else if cfg!(target_arch = "riscv64") {
        "riscv64"
    } else if cfg!(target_arch = "wasm32") {
        "wasm32"
    } else if cfg!(target_arch = "wasm64") {
        "wasm64"
    } else {
        "unknown"
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfgContext {
    pub os: TargetOs,
    pub arch: String,
    pub no_alloc: bool,
    pub freestanding: bool,
    pub test: bool,
    pub bench: bool,
    pub bench_name: Option<String>,
}

impl Default for CfgContext {
    fn default() -> Self {
        Self::host()
    }
}

impl CfgContext {
    pub fn host() -> Self {
        Self {
            os: TargetOs::host(),
            arch: host_arch_str().to_string(),
            no_alloc: false,
            freestanding: false,
            test: false,
            bench: false,
            bench_name: None,
        }
    }

    pub fn new(os: TargetOs, arch: &str, no_alloc: bool) -> Self {
        Self {
            os,
            arch: normalize_arch(arch),
            no_alloc,
            freestanding: false,
            test: false,
            bench: false,
            bench_name: None,
        }
    }

    pub fn with_no_alloc(&self, no_alloc: bool) -> Self {
        Self {
            os: self.os,
            arch: self.arch.clone(),
            no_alloc,
            freestanding: self.freestanding,
            test: self.test,
            bench: self.bench,
            bench_name: self.bench_name.clone(),
        }
    }

    pub fn with_freestanding(&self, freestanding: bool) -> Self {
        Self {
            os: self.os,
            arch: self.arch.clone(),
            no_alloc: self.no_alloc || freestanding,
            freestanding,
            test: self.test,
            bench: self.bench,
            bench_name: self.bench_name.clone(),
        }
    }

    pub fn with_test(&self, test: bool) -> Self {
        Self {
            os: self.os,
            arch: self.arch.clone(),
            no_alloc: self.no_alloc,
            freestanding: self.freestanding,
            test,
            bench: self.bench,
            bench_name: self.bench_name.clone(),
        }
    }

    pub fn with_bench(&self, bench: bool) -> Self {
        Self {
            os: self.os,
            arch: self.arch.clone(),
            no_alloc: self.no_alloc,
            freestanding: self.freestanding,
            test: self.test,
            bench,
            bench_name: if bench { self.bench_name.clone() } else { None },
        }
    }

    pub fn with_bench_name(&self, bench_name: Option<String>) -> Self {
        let normalized = bench_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Self {
            os: self.os,
            arch: self.arch.clone(),
            no_alloc: self.no_alloc,
            freestanding: self.freestanding,
            test: self.test,
            bench: self.bench || normalized.is_some(),
            bench_name: normalized,
        }
    }

    pub fn family(&self) -> &'static str {
        if self.os == TargetOs::Wasi || matches!(self.arch.as_str(), "wasm32" | "wasm64") {
            "wasm"
        } else {
            self.os.family()
        }
    }

    pub fn is_wasm(&self) -> bool {
        self.os == TargetOs::Wasi || matches!(self.arch.as_str(), "wasm32" | "wasm64")
    }

    pub fn eval(&self, pred: &CfgPredicate) -> bool {
        self.eval_depth(pred, 0)
    }

    fn eval_depth(&self, pred: &CfgPredicate, depth: usize) -> bool {
        if depth > 128 {
            return false;
        }
        match pred {
            CfgPredicate::All(preds) => preds.iter().all(|p| self.eval_depth(p, depth + 1)),
            CfgPredicate::Any(preds) => preds.iter().any(|p| self.eval_depth(p, depth + 1)),
            CfgPredicate::Not(inner) => !self.eval_depth(inner, depth + 1),
            CfgPredicate::Flag(flag) => match flag.trim().to_ascii_lowercase().as_str() {
                "unix" => self.os.is_unix(),
                "windows" | "win32" | "win64" => self.os.is_windows(),
                "linux" => self.os == TargetOs::Linux,
                "macos" | "darwin" | "osx" => self.os == TargetOs::Macos,
                "freebsd" => self.os == TargetOs::Freebsd,
                "wasi" => self.os == TargetOs::Wasi,
                "wasm" => self.is_wasm(),
                "no_alloc" => self.no_alloc,
                "freestanding" => self.freestanding,
                "test" => self.test,
                "bench" => self.bench,
                _ => false,
            },
            CfgPredicate::KeyValue { key, value } => {
                match key.trim().to_ascii_lowercase().as_str() {
                    "os" | "target_os" => TargetOs::from_str(value).is_some_and(|o| o == self.os),
                    "family" | "target_family" => value.trim().eq_ignore_ascii_case(self.family()),
                    "arch" | "target_arch" => normalize_arch(value) == normalize_arch(&self.arch),
                    "bench" => {
                        self.bench
                            && self
                                .bench_name
                                .as_deref()
                                .is_none_or(|sel| sel.trim().eq_ignore_ascii_case(value.trim()))
                    }
                    _ => false,
                }
            }
        }
    }
}

/// Returns `true` iff all `#[cfg(...)]` attributes in `attrs` evaluate to true under `ctx`.
pub fn attrs_active(attrs: &[Attribute], ctx: &CfgContext) -> bool {
    attrs.iter().all(|a| {
        if a.name == "cfg" {
            a.cfg.as_ref().is_some_and(|p| ctx.eval(p))
        } else {
            true
        }
    })
}

/// Deterministically filters out all `#[cfg(...)]`-disabled directives, items, fields,
/// variants, methods, delegates, match arms, and statements in `program`.
pub fn filter_cfg(program: &mut Program, ctx: &CfgContext) {
    // Evaluate `no_alloc` directives under `ctx` first so `#[cfg(not(no_alloc))] no_alloc`
    // is never self-contradictorily stripped after setting `prog_no_alloc = true`.
    let mut prog_no_alloc = ctx.no_alloc;
    let mut prog_freestanding = ctx.freestanding;
    let mut kept_no_alloc = Vec::with_capacity(program.directives.len());
    for d in &program.directives {
        if matches!(d, Directive::NoAlloc { .. } | Directive::Freestanding { .. }) {
            let active = attrs_active(d.attrs(), ctx);
            if active {
                prog_no_alloc = true;
                if matches!(d, Directive::Freestanding { .. }) {
                    prog_freestanding = true;
                }
            }
            kept_no_alloc.push(Some(active));
        } else {
            kept_no_alloc.push(None);
        }
    }
    let prog_ctx = ctx
        .with_no_alloc(prog_no_alloc)
        .with_freestanding(prog_freestanding);

    let mut idx = 0usize;
    program.directives.retain(|d| {
        let keep = match kept_no_alloc[idx] {
            Some(active) => active,
            None => attrs_active(d.attrs(), &prog_ctx),
        };
        idx += 1;
        keep
    });
    filter_items(&mut program.items, &prog_ctx);
}

pub fn filter_cfg_owned(mut program: Program, ctx: &CfgContext) -> Program {
    filter_cfg(&mut program, ctx);
    program
}

fn filter_items(items: &mut Vec<Item>, ctx: &CfgContext) {
    items.retain(|item| attrs_active(&item.attrs, ctx));
    for item in items.iter_mut() {
        match &mut item.kind {
            ItemKind::Module(m) => {
                let mut mod_no_alloc = ctx.no_alloc;
                let mut mod_freestanding = ctx.freestanding;
                let mut kept_no_alloc = Vec::with_capacity(m.directives.len());
                for d in &m.directives {
                    if matches!(d, Directive::NoAlloc { .. } | Directive::Freestanding { .. }) {
                        let active = attrs_active(d.attrs(), ctx);
                        if active {
                            mod_no_alloc = true;
                            if matches!(d, Directive::Freestanding { .. }) {
                                mod_freestanding = true;
                            }
                        }
                        kept_no_alloc.push(Some(active));
                    } else {
                        kept_no_alloc.push(None);
                    }
                }
                let mod_ctx = ctx
                    .with_no_alloc(mod_no_alloc)
                    .with_freestanding(mod_freestanding);
                let mut idx = 0usize;
                m.directives.retain(|d| {
                    let keep = match kept_no_alloc[idx] {
                        Some(active) => active,
                        None => attrs_active(d.attrs(), &mod_ctx),
                    };
                    idx += 1;
                    keep
                });
                filter_items(&mut m.items, &mod_ctx);
            }
            ItemKind::Const(c) => {
                filter_expr(&mut c.value, ctx);
            }
            ItemKind::Static(s) => {
                if let Some(ref mut v) = s.value {
                    filter_expr(v, ctx);
                }
            }
            ItemKind::GlobalAsm(_) => {}
            ItemKind::TypeAlias(ta) => {
                if let Some(ref mut r) = ta.refinement {
                    filter_expr(r, ctx);
                }
            }
            ItemKind::Struct(st) => {
                st.fields.retain(|f| attrs_active(&f.attrs, ctx));
                for inv in &mut st.invariants {
                    filter_expr(inv, ctx);
                }
            }
            ItemKind::Enum(en) => {
                en.variants.retain(|v| attrs_active(&v.attrs, ctx));
            }
            ItemKind::Trait(tr) => {
                tr.methods.retain(|m| attrs_active(&m.attrs, ctx));
                for m in &mut tr.methods {
                    filter_fn(m, ctx);
                }
            }
            ItemKind::Impl(im) => {
                im.delegates.retain(|d| attrs_active(&d.attrs, ctx));
                im.methods.retain(|m| attrs_active(&m.attrs, ctx));
                for m in &mut im.methods {
                    filter_fn(m, ctx);
                }
            }
            ItemKind::Extend(ex) => {
                ex.methods.retain(|m| attrs_active(&m.attrs, ctx));
                for m in &mut ex.methods {
                    filter_fn(m, ctx);
                }
            }
            ItemKind::ExternSpec(es) => {
                es.methods.retain(|m| attrs_active(&m.attrs, ctx));
                for m in &mut es.methods {
                    filter_fn(m, ctx);
                }
            }
            ItemKind::Factory(fac) => {
                for f in &mut fac.fields {
                    match &mut f.kind {
                        FactoryFieldKind::Expr(e) => filter_expr(e, ctx),
                        FactoryFieldKind::LazyBlock(b) | FactoryFieldKind::Sequence(b) => {
                            filter_block(b, ctx);
                        }
                    }
                }
                for t in &mut fac.transients {
                    filter_expr(&mut t.default, ctx);
                }
                for tr in &mut fac.traits {
                    for f in &mut tr.fields {
                        match &mut f.kind {
                            FactoryFieldKind::Expr(e) => filter_expr(e, ctx),
                            FactoryFieldKind::LazyBlock(b) | FactoryFieldKind::Sequence(b) => {
                                filter_block(b, ctx);
                            }
                        }
                    }
                    for t in &mut tr.transients {
                        filter_expr(&mut t.default, ctx);
                    }
                    for b in &mut tr.after_build {
                        filter_block(b, ctx);
                    }
                }
                for b in &mut fac.after_build {
                    filter_block(b, ctx);
                }
            }
            ItemKind::Fn(f) => {
                filter_fn(f, ctx);
            }
        }
    }
}

fn filter_fn(f: &mut FnDecl, ctx: &CfgContext) {
    for p in &mut f.params {
        if let Param::Regular {
            default: Some(ref mut expr),
            ..
        } = p
        {
            filter_expr(expr, ctx);
        }
    }
    for c in &mut f.contracts {
        filter_expr(&mut c.expr, ctx);
    }
    if let Some(ref mut body) = f.body {
        match body {
            FnBody::Expr(expr) => filter_expr(expr, ctx),
            FnBody::Block(stmts) => filter_stmts(stmts, ctx),
        }
    }
}

fn filter_stmts(stmts: &mut Vec<Stmt>, ctx: &CfgContext) {
    stmts.retain(|s| attrs_active(&s.attrs, ctx));
    for stmt in stmts.iter_mut() {
        match &mut stmt.kind {
            StmtKind::Expr(e) => filter_expr(e, ctx),
            StmtKind::TypedLet { value, .. } => filter_expr(value, ctx),
            StmtKind::Assign { target, value, .. } => {
                match target {
                    crate::AssignTarget::Expr(e) => filter_expr(e, ctx),
                    crate::AssignTarget::Multi(exprs) => {
                        for e in exprs {
                            filter_expr(e, ctx);
                        }
                    }
                    crate::AssignTarget::Tuple(_) | crate::AssignTarget::StructFields(_) => {}
                }
                filter_expr(value, ctx);
            }
            StmtKind::Return { value, guard } => {
                if let Some(e) = value {
                    filter_expr(e, ctx);
                }
                if let Some(g) = guard {
                    filter_guard(g, ctx);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(g) = guard {
                    filter_guard(g, ctx);
                }
            }
            StmtKind::While {
                cond,
                contracts,
                body,
            } => {
                filter_expr(cond, ctx);
                for c in contracts {
                    filter_expr(&mut c.expr, ctx);
                }
                filter_stmts(body, ctx);
            }
            StmtKind::For { iter, body, .. } => {
                filter_expr(iter, ctx);
                filter_stmts(body, ctx);
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                filter_stmts(body, ctx);
            }
        }
    }
}

fn filter_guard(guard: &mut crate::PostfixGuard, ctx: &CfgContext) {
    match guard {
        crate::PostfixGuard::If(e) | crate::PostfixGuard::Unless(e) => filter_expr(e, ctx),
    }
}

fn filter_if_cond(cond: &mut IfCond, ctx: &CfgContext) {
    match cond {
        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => filter_expr(e, ctx),
    }
}

fn filter_block(block: &mut Block, ctx: &CfgContext) {
    filter_stmts(&mut block.body, ctx);
}

fn filter_expr(expr: &mut Expr, ctx: &CfgContext) {
    match &mut expr.kind {
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::Nil
        | ExprKind::StringLit(_)
        | ExprKind::Symbol(_)
        | ExprKind::Ident(_)
        | ExprKind::FieldRef(_) => {}
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let crate::StringPart::Expr(e) = p {
                    filter_expr(e, ctx);
                }
            }
        }
        ExprKind::ArrayLit(elems) | ExprKind::Tuple(elems) | ExprKind::Yield(elems) => {
            for e in elems {
                filter_expr(e, ctx);
            }
        }
        ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
            filter_expr(inner, ctx);
        }
        ExprKind::Binary { left, right, .. } => {
            filter_expr(left, ctx);
            filter_expr(right, ctx);
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                filter_expr(s, ctx);
            }
            if let Some(e) = end {
                filter_expr(e, ctx);
            }
        }
        ExprKind::Path { base, .. }
        | ExprKind::FieldAccess { base, .. }
        | ExprKind::MethodRef { receiver: base, .. } => {
            filter_expr(base, ctx);
        }
        ExprKind::Call {
            callee,
            type_args,
            args,
            block,
        } => {
            filter_expr(callee, ctx);
            for ta in type_args {
                if let TypeArg::ConstExpr(e) = ta {
                    filter_expr(e, ctx);
                }
            }
            for a in args {
                filter_expr(&mut a.value, ctx);
            }
            if let Some(b) = block {
                filter_block(b, ctx);
            }
        }
        ExprKind::Index { base, index } => {
            filter_expr(base, ctx);
            filter_expr(index, ctx);
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            filter_if_cond(cond, ctx);
            filter_stmts(then_branch, ctx);
            for (c, b) in elsifs {
                filter_if_cond(c, ctx);
                filter_stmts(b, ctx);
            }
            if let Some(eb) = else_branch {
                filter_stmts(eb, ctx);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            filter_expr(scrutinee, ctx);
            arms.retain(|a| attrs_active(&a.attrs, ctx));
            for arm in arms {
                filter_stmts(&mut arm.body, ctx);
            }
        }
        ExprKind::OrControl { expr: inner, fallback } => {
            filter_expr(inner, ctx);
            match fallback {
                crate::OrFallback::Return(Some(e)) | crate::OrFallback::Expr(e) => {
                    filter_expr(e, ctx);
                }
                crate::OrFallback::Block(stmts) => filter_stmts(stmts, ctx),
                crate::OrFallback::Return(None)
                | crate::OrFallback::Next
                | crate::OrFallback::Break => {}
            }
        }
        ExprKind::Lambda {
            body, block_body, ..
        } => {
            filter_expr(body, ctx);
            if let Some(stmts) = block_body {
                filter_stmts(stmts, ctx);
            }
        }
        ExprKind::InlineAsm(asm) => {
            for op in &mut asm.operands {
                if let crate::AsmOperand::In { expr, .. } = op {
                    filter_expr(expr, ctx);
                }
            }
        }
        ExprKind::TrustedBlock { body, .. }
        | ExprKind::SaturatingBlock { body }
        | ExprKind::FastMathBlock { body } => {
            filter_stmts(body, ctx);
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                filter_stmts(&mut arm.body, ctx);
            }
            filter_stmts(fallback, ctx);
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            for arm in arms {
                filter_stmts(&mut arm.body, ctx);
            }
            filter_stmts(fallback, ctx);
        }
        ExprKind::Forall { domain, body, .. } => {
            filter_expr(domain, ctx);
            filter_expr(body, ctx);
        }
        ExprKind::StructUpdate { base, updates } => {
            filter_expr(base, ctx);
            for (_, e) in updates {
                filter_expr(e, ctx);
            }
        }
        ExprKind::MapLit(pairs) => {
            for (k, v) in pairs {
                filter_expr(k, ctx);
                filter_expr(v, ctx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FieldDecl, FnModifiers, ModuleBlock, Span, StructDecl, TypeExpr, TypeKind};

    fn cfg_attr(pred: CfgPredicate) -> Attribute {
        Attribute {
            name: "cfg".to_string(),
            args: Vec::new(),
            cfg: Some(pred),
            span: Span::default(),
        }
    }

    #[test]
    fn target_os_parsing_and_families() {
        assert_eq!(TargetOs::from_str("linux"), Some(TargetOs::Linux));
        assert_eq!(TargetOs::from_str("macos"), Some(TargetOs::Macos));
        assert_eq!(TargetOs::from_str("darwin"), Some(TargetOs::Macos));
        assert_eq!(TargetOs::from_str("windows"), Some(TargetOs::Windows));
        assert_eq!(TargetOs::from_str("wasi"), Some(TargetOs::Wasi));
        assert_eq!(TargetOs::from_str("freebsd"), Some(TargetOs::Freebsd));
        assert_eq!(TargetOs::from_str("bogus"), None);

        assert!(TargetOs::Linux.is_unix());
        assert!(TargetOs::Macos.is_unix());
        assert!(TargetOs::Freebsd.is_unix());
        assert!(!TargetOs::Windows.is_unix());
        assert!(TargetOs::Windows.is_windows());
        assert_eq!(TargetOs::Linux.family(), "unix");
        assert_eq!(TargetOs::Windows.family(), "windows");
        assert_eq!(TargetOs::Wasi.family(), "wasm");
    }

    #[test]
    fn cfg_predicate_evaluation_all_any_not_and_aliases() {
        let linux_x64 = CfgContext::new(TargetOs::Linux, "x86_64", false);
        let mac_arm64 = CfgContext::new(TargetOs::Macos, "arm64", true);
        let win_x64 = CfgContext::new(TargetOs::Windows, "amd64", false);
        let wasm_bare = CfgContext::new(TargetOs::Unknown, "wasm32", true);
        let wasm_wasi = CfgContext::new(TargetOs::Wasi, "wasm32", false);

        // os = "..."
        let p_linux = CfgPredicate::KeyValue {
            key: "os".into(),
            value: "linux".into(),
        };
        assert!(linux_x64.eval(&p_linux));
        assert!(!win_x64.eval(&p_linux));

        // family = "unix" & shorthands
        let p_unix_kv = CfgPredicate::KeyValue {
            key: "family".into(),
            value: "unix".into(),
        };
        let p_unix_flag = CfgPredicate::Flag("unix".into());
        assert!(linux_x64.eval(&p_unix_kv));
        assert!(mac_arm64.eval(&p_unix_kv));
        assert!(!win_x64.eval(&p_unix_kv));
        assert!(linux_x64.eval(&p_unix_flag));
        assert!(mac_arm64.eval(&p_unix_flag));
        assert!(!win_x64.eval(&p_unix_flag));

        // arch aliases: arm64 == aarch64
        let p_arm64 = CfgPredicate::KeyValue {
            key: "arch".into(),
            value: "aarch64".into(),
        };
        let p_arm64_alias = CfgPredicate::KeyValue {
            key: "arch".into(),
            value: "arm64".into(),
        };
        assert!(mac_arm64.eval(&p_arm64));
        assert!(mac_arm64.eval(&p_arm64_alias));
        assert!(!linux_x64.eval(&p_arm64));

        // wasm family & shorthand covers both wasm32-unknown and wasm32-wasi
        let p_wasm_fam = CfgPredicate::KeyValue {
            key: "family".into(),
            value: "wasm".into(),
        };
        let p_wasm_flag = CfgPredicate::Flag("wasm".into());
        assert!(wasm_bare.eval(&p_wasm_fam));
        assert!(wasm_bare.eval(&p_wasm_flag));
        assert!(wasm_wasi.eval(&p_wasm_fam));
        assert!(wasm_wasi.eval(&p_wasm_flag));
        assert!(!linux_x64.eval(&p_wasm_flag));

        // no_alloc & test
        let p_no_alloc = CfgPredicate::Flag("no_alloc".into());
        assert!(mac_arm64.eval(&p_no_alloc));
        assert!(!linux_x64.eval(&p_no_alloc));

        let p_test = CfgPredicate::Flag("test".into());
        let p_not_test = CfgPredicate::Not(Box::new(p_test.clone()));
        assert!(!linux_x64.eval(&p_test));
        assert!(linux_x64.eval(&p_not_test));
        let linux_test = linux_x64.with_test(true);
        assert!(linux_test.eval(&p_test));
        assert!(!linux_test.eval(&p_not_test));

        let p_bench = CfgPredicate::Flag("bench".into());
        let p_not_bench = CfgPredicate::Not(Box::new(p_bench.clone()));
        assert!(!linux_x64.eval(&p_bench));
        assert!(linux_x64.eval(&p_not_bench));
        assert!(!linux_test.eval(&p_bench));
        let linux_bench = linux_x64.with_bench(true);
        assert!(linux_bench.eval(&p_bench));
        assert!(!linux_bench.eval(&p_not_bench));
        assert!(!linux_bench.eval(&p_test));
        assert!(linux_bench.with_test(true).eval(&p_bench));

        let p_bench_sort = CfgPredicate::KeyValue {
            key: "bench".into(),
            value: "sort".into(),
        };
        let p_bench_hash = CfgPredicate::KeyValue {
            key: "bench".into(),
            value: "hash".into(),
        };
        assert!(!linux_x64.eval(&p_bench_sort));
        assert!(linux_bench.eval(&p_bench_sort));
        assert!(linux_bench.eval(&p_bench_hash));
        let linux_bench_sort = linux_x64.with_bench_name(Some("sort".into()));
        assert!(linux_bench_sort.eval(&p_bench));
        assert!(linux_bench_sort.eval(&p_bench_sort));
        assert!(!linux_bench_sort.eval(&p_bench_hash));

        // nested all / any / not
        let p_complex = CfgPredicate::All(vec![
            CfgPredicate::Any(vec![
                CfgPredicate::Flag("unix".into()),
                CfgPredicate::KeyValue {
                    key: "os".into(),
                    value: "wasi".into(),
                },
            ]),
            CfgPredicate::Not(Box::new(CfgPredicate::KeyValue {
                key: "os".into(),
                value: "macos".into(),
            })),
        ]);
        assert!(linux_x64.eval(&p_complex));
        assert!(!mac_arm64.eval(&p_complex));
        assert!(!win_x64.eval(&p_complex));
        assert!(wasm_wasi.eval(&p_complex));
    }

    #[test]
    fn filter_cfg_prunes_directives_items_fields_and_statements() {
        let dummy_ty = TypeExpr {
            kind: TypeKind::Named {
                path: vec!["Int64".into()],
                args: Vec::new(),
            },
            span: Span::default(),
        };
        let mut prog = Program {
            module: Some("CfgTest".into()),
            directives: vec![
                Directive::NoAlloc {
                    attrs: Vec::new(),
                    span: Span::default(),
                },
                Directive::Import {
                    attrs: vec![cfg_attr(CfgPredicate::Flag("windows".into()))],
                    path: vec!["std".into(), "win".into()],
                    alias: None,
                    span: Span::default(),
                },
                Directive::Import {
                    attrs: vec![cfg_attr(CfgPredicate::Flag("unix".into()))],
                    path: vec!["std".into(), "posix".into()],
                    alias: None,
                    span: Span::default(),
                },
            ],
            items: vec![
                Item {
                    attrs: Vec::new(),
                    kind: ItemKind::Struct(StructDecl {
                        is_pub: true,
                        is_view: false,
                        is_linear: false,
                        name: "Handle".into(),
                        generics: Vec::new(),
                        fields: vec![
                            FieldDecl {
                                attrs: vec![cfg_attr(CfgPredicate::Flag("unix".into()))],
                                name: "fd".into(),
                                ty: dummy_ty.clone(),
                                span: Span::default(),
                            },
                            FieldDecl {
                                attrs: vec![cfg_attr(CfgPredicate::Flag("windows".into()))],
                                name: "win_handle".into(),
                                ty: dummy_ty.clone(),
                                span: Span::default(),
                            },
                        ],
                        invariants: Vec::new(),
                    }),
                    span: Span::default(),
                },
                Item {
                    attrs: vec![cfg_attr(CfgPredicate::Flag("no_alloc".into()))],
                    kind: ItemKind::Module(ModuleBlock {
                        name: "Kernel".into(),
                        directives: Vec::new(),
                        items: vec![Item {
                            attrs: Vec::new(),
                            kind: ItemKind::Fn(FnDecl {
                                attrs: Vec::new(),
                                modifiers: FnModifiers::default(),
                                name: "pick".into(),
                                generics: Vec::new(),
                                params: Vec::new(),
                                ret: None,
                                extern_alias: None,
                                contracts: Vec::new(),
                                body: Some(FnBody::Block(vec![
                                    Stmt {
                                        attrs: vec![cfg_attr(CfgPredicate::Flag("windows".into()))],
                                        kind: StmtKind::Expr(Expr {
                                            kind: ExprKind::IntLit("1".into()),
                                            span: Span::default(),
                                        }),
                                        span: Span::default(),
                                    },
                                    Stmt {
                                        attrs: vec![cfg_attr(CfgPredicate::Flag("unix".into()))],
                                        kind: StmtKind::Expr(Expr {
                                            kind: ExprKind::IntLit("2".into()),
                                            span: Span::default(),
                                        }),
                                        span: Span::default(),
                                    },
                                ])),
                                span: Span::default(),
                            }),
                            span: Span::default(),
                        }],
                    }),
                    span: Span::default(),
                },
            ],
        };

        let ctx = CfgContext::new(TargetOs::Linux, "x86_64", false);
        filter_cfg(&mut prog, &ctx);

        // NoAlloc + unix import remain; windows import dropped
        assert_eq!(prog.directives.len(), 2);
        assert!(matches!(&prog.directives[1], Directive::Import { path, .. } if path == &["std", "posix"]));

        // Struct has only `fd`
        if let ItemKind::Struct(st) = &prog.items[0].kind {
            assert_eq!(st.fields.len(), 1);
            assert_eq!(st.fields[0].name, "fd");
        } else {
            panic!("expected struct");
        }

        // `#[cfg(no_alloc)] module Kernel` kept because program declared `no_alloc`,
        // and inside `pick` only the unix statement ("2") remains.
        assert_eq!(prog.items.len(), 2);
        if let ItemKind::Module(m) = &prog.items[1].kind {
            if let ItemKind::Fn(f) = &m.items[0].kind {
                if let Some(FnBody::Block(stmts)) = &f.body {
                    assert_eq!(stmts.len(), 1);
                    assert!(matches!(
                        &stmts[0].kind,
                        StmtKind::Expr(Expr { kind: ExprKind::IntLit(s), .. }) if s == "2"
                    ));
                } else {
                    panic!("expected block body");
                }
            } else {
                panic!("expected fn");
            }
        } else {
            panic!("expected module");
        }
    }
}
