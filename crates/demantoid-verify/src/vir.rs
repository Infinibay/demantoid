use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fmt;

use demantoid_ast::*;
use demantoid_typeck::{CheckedProgram, Ty};

use crate::bigint::BigInt;

pub fn i64_min() -> BigInt {
    BigInt::from_i128(i64::MIN as i128)
}

pub fn i64_max() -> BigInt {
    BigInt::from_i128(i64::MAX as i128)
}

pub fn u64_max() -> BigInt {
    BigInt::from_u128(u64::MAX as u128)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum VirType {
    Int,
    Bool,
    Unit,
    Struct(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum VirExpr {
    Int(BigInt),
    Bool(bool),
    Unit,
    Var(String),
    Neg(Box<VirExpr>),
    Not(Box<VirExpr>),
    Add(Box<VirExpr>, Box<VirExpr>),
    Sub(Box<VirExpr>, Box<VirExpr>),
    Mul(Box<VirExpr>, Box<VirExpr>),
    TDiv(Box<VirExpr>, Box<VirExpr>),
    TMod(Box<VirExpr>, Box<VirExpr>),
    BitAnd(Box<VirExpr>, Box<VirExpr>),
    BitOr(Box<VirExpr>, Box<VirExpr>),
    BitXor(Box<VirExpr>, Box<VirExpr>),
    Shl(Box<VirExpr>, Box<VirExpr>),
    Shr(Box<VirExpr>, Box<VirExpr>),
    Eq(Box<VirExpr>, Box<VirExpr>),
    Ne(Box<VirExpr>, Box<VirExpr>),
    Lt(Box<VirExpr>, Box<VirExpr>),
    Le(Box<VirExpr>, Box<VirExpr>),
    Gt(Box<VirExpr>, Box<VirExpr>),
    Ge(Box<VirExpr>, Box<VirExpr>),
    And(Box<VirExpr>, Box<VirExpr>),
    Or(Box<VirExpr>, Box<VirExpr>),
    Implies(Box<VirExpr>, Box<VirExpr>),
    Ite(Box<VirExpr>, Box<VirExpr>, Box<VirExpr>),
    Let {
        name: String,
        val: Box<VirExpr>,
        body: Box<VirExpr>,
    },
    Field {
        base: Box<VirExpr>,
        field: String,
    },
    StructUpdate {
        base: Box<VirExpr>,
        updates: Vec<(String, VirExpr)>,
    },
    FnCall {
        name: String,
        args: Vec<VirExpr>,
    },
    /// Uninterpreted / opaque expression (conservatively treated as an arbitrary fresh value)
    Opaque(String),
}

impl VirExpr {
    pub fn int(v: i64) -> Self {
        VirExpr::Int(BigInt::from_i64(v))
    }

    pub fn not(e: VirExpr) -> Self {
        VirExpr::Not(Box::new(e))
    }

    pub fn and(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::And(Box::new(a), Box::new(b))
    }

    pub fn or(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::Or(Box::new(a), Box::new(b))
    }

    pub fn implies(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::Implies(Box::new(a), Box::new(b))
    }

    pub fn eq(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::Eq(Box::new(a), Box::new(b))
    }

    pub fn ne(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::Ne(Box::new(a), Box::new(b))
    }

    pub fn lt(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::Lt(Box::new(a), Box::new(b))
    }

    pub fn le(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::Le(Box::new(a), Box::new(b))
    }

    pub fn gt(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::Gt(Box::new(a), Box::new(b))
    }

    pub fn ge(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::Ge(Box::new(a), Box::new(b))
    }

    pub fn add(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::Add(Box::new(a), Box::new(b))
    }

    pub fn sub(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::Sub(Box::new(a), Box::new(b))
    }

    pub fn mul(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::Mul(Box::new(a), Box::new(b))
    }

    pub fn tdiv(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::TDiv(Box::new(a), Box::new(b))
    }

    pub fn tmod(a: VirExpr, b: VirExpr) -> Self {
        VirExpr::TMod(Box::new(a), Box::new(b))
    }

    pub fn ite(c: VirExpr, t: VirExpr, e: VirExpr) -> Self {
        VirExpr::Ite(Box::new(c), Box::new(t), Box::new(e))
    }

    fn collect_free_vars(&self, bound: &mut HashSet<String>, out: &mut HashSet<String>) {
        match self {
            VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Opaque(_) => {}
            VirExpr::Var(name) => {
                if !bound.contains(name) {
                    out.insert(name.clone());
                }
            }
            VirExpr::Neg(a) | VirExpr::Not(a) | VirExpr::Field { base: a, .. } => {
                a.collect_free_vars(bound, out);
            }
            VirExpr::Add(a, b)
            | VirExpr::Sub(a, b)
            | VirExpr::Mul(a, b)
            | VirExpr::TDiv(a, b)
            | VirExpr::TMod(a, b)
            | VirExpr::BitAnd(a, b)
            | VirExpr::BitOr(a, b)
            | VirExpr::BitXor(a, b)
            | VirExpr::Shl(a, b)
            | VirExpr::Shr(a, b)
            | VirExpr::Eq(a, b)
            | VirExpr::Ne(a, b)
            | VirExpr::Lt(a, b)
            | VirExpr::Le(a, b)
            | VirExpr::Gt(a, b)
            | VirExpr::Ge(a, b)
            | VirExpr::And(a, b)
            | VirExpr::Or(a, b)
            | VirExpr::Implies(a, b) => {
                a.collect_free_vars(bound, out);
                b.collect_free_vars(bound, out);
            }
            VirExpr::Ite(c, t, e) => {
                c.collect_free_vars(bound, out);
                t.collect_free_vars(bound, out);
                e.collect_free_vars(bound, out);
            }
            VirExpr::Let { name, val, body } => {
                val.collect_free_vars(bound, out);
                let inserted = bound.insert(name.clone());
                body.collect_free_vars(bound, out);
                if inserted {
                    bound.remove(name);
                }
            }
            VirExpr::StructUpdate { base, updates } => {
                base.collect_free_vars(bound, out);
                for (_, v) in updates {
                    v.collect_free_vars(bound, out);
                }
            }
            VirExpr::FnCall { args, .. } => {
                for a in args {
                    a.collect_free_vars(bound, out);
                }
            }
        }
    }

    fn collect_all_vars(&self, out: &mut HashSet<String>) {
        match self {
            VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Opaque(_) => {}
            VirExpr::Var(name) => {
                out.insert(name.clone());
            }
            VirExpr::Neg(a) | VirExpr::Not(a) | VirExpr::Field { base: a, .. } => {
                a.collect_all_vars(out);
            }
            VirExpr::Add(a, b)
            | VirExpr::Sub(a, b)
            | VirExpr::Mul(a, b)
            | VirExpr::TDiv(a, b)
            | VirExpr::TMod(a, b)
            | VirExpr::BitAnd(a, b)
            | VirExpr::BitOr(a, b)
            | VirExpr::BitXor(a, b)
            | VirExpr::Shl(a, b)
            | VirExpr::Shr(a, b)
            | VirExpr::Eq(a, b)
            | VirExpr::Ne(a, b)
            | VirExpr::Lt(a, b)
            | VirExpr::Le(a, b)
            | VirExpr::Gt(a, b)
            | VirExpr::Ge(a, b)
            | VirExpr::And(a, b)
            | VirExpr::Or(a, b)
            | VirExpr::Implies(a, b) => {
                a.collect_all_vars(out);
                b.collect_all_vars(out);
            }
            VirExpr::Ite(c, t, e) => {
                c.collect_all_vars(out);
                t.collect_all_vars(out);
                e.collect_all_vars(out);
            }
            VirExpr::Let { name, val, body } => {
                out.insert(name.clone());
                val.collect_all_vars(out);
                body.collect_all_vars(out);
            }
            VirExpr::StructUpdate { base, updates } => {
                base.collect_all_vars(out);
                for (_, v) in updates {
                    v.collect_all_vars(out);
                }
            }
            VirExpr::FnCall { args, .. } => {
                for a in args {
                    a.collect_all_vars(out);
                }
            }
        }
    }

    pub fn substitute(&self, subst: &HashMap<String, VirExpr>) -> VirExpr {
        if subst.is_empty() {
            return self.clone();
        }
        match self {
            VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Opaque(_) => self.clone(),
            VirExpr::Var(name) => subst.get(name).cloned().unwrap_or_else(|| self.clone()),
            VirExpr::Neg(a) => VirExpr::Neg(Box::new(a.substitute(subst))),
            VirExpr::Not(a) => VirExpr::Not(Box::new(a.substitute(subst))),
            VirExpr::Add(a, b) => VirExpr::add(a.substitute(subst), b.substitute(subst)),
            VirExpr::Sub(a, b) => VirExpr::sub(a.substitute(subst), b.substitute(subst)),
            VirExpr::Mul(a, b) => VirExpr::mul(a.substitute(subst), b.substitute(subst)),
            VirExpr::TDiv(a, b) => VirExpr::tdiv(a.substitute(subst), b.substitute(subst)),
            VirExpr::TMod(a, b) => VirExpr::tmod(a.substitute(subst), b.substitute(subst)),
            VirExpr::BitAnd(a, b) => {
                VirExpr::BitAnd(Box::new(a.substitute(subst)), Box::new(b.substitute(subst)))
            }
            VirExpr::BitOr(a, b) => {
                VirExpr::BitOr(Box::new(a.substitute(subst)), Box::new(b.substitute(subst)))
            }
            VirExpr::BitXor(a, b) => {
                VirExpr::BitXor(Box::new(a.substitute(subst)), Box::new(b.substitute(subst)))
            }
            VirExpr::Shl(a, b) => {
                VirExpr::Shl(Box::new(a.substitute(subst)), Box::new(b.substitute(subst)))
            }
            VirExpr::Shr(a, b) => {
                VirExpr::Shr(Box::new(a.substitute(subst)), Box::new(b.substitute(subst)))
            }
            VirExpr::Eq(a, b) => VirExpr::eq(a.substitute(subst), b.substitute(subst)),
            VirExpr::Ne(a, b) => VirExpr::ne(a.substitute(subst), b.substitute(subst)),
            VirExpr::Lt(a, b) => VirExpr::lt(a.substitute(subst), b.substitute(subst)),
            VirExpr::Le(a, b) => VirExpr::le(a.substitute(subst), b.substitute(subst)),
            VirExpr::Gt(a, b) => VirExpr::gt(a.substitute(subst), b.substitute(subst)),
            VirExpr::Ge(a, b) => VirExpr::ge(a.substitute(subst), b.substitute(subst)),
            VirExpr::And(a, b) => VirExpr::and(a.substitute(subst), b.substitute(subst)),
            VirExpr::Or(a, b) => VirExpr::or(a.substitute(subst), b.substitute(subst)),
            VirExpr::Implies(a, b) => VirExpr::implies(a.substitute(subst), b.substitute(subst)),
            VirExpr::Ite(c, t, e) => {
                VirExpr::ite(c.substitute(subst), t.substitute(subst), e.substitute(subst))
            }
            VirExpr::Let { name, val, body } => {
                let new_val = val.substitute(subst);
                let mut inner_subst = subst.clone();
                inner_subst.remove(name);
                if inner_subst.is_empty() {
                    return VirExpr::Let {
                        name: name.clone(),
                        val: Box::new(new_val),
                        body: body.clone(),
                    };
                }
                // Capture-avoiding substitution: if `name` appears free in any
                // replacement expression of `inner_subst`, alpha-rename `name`.
                let mut subst_fv = HashSet::new();
                for v in inner_subst.values() {
                    v.collect_free_vars(&mut HashSet::new(), &mut subst_fv);
                }
                if subst_fv.contains(name) {
                    let mut used = subst_fv;
                    body.collect_all_vars(&mut used);
                    for k in inner_subst.keys() {
                        used.insert(k.clone());
                    }
                    let mut idx = 0usize;
                    let fresh = loop {
                        let cand = format!("{name}__a{idx}");
                        if !used.contains(&cand) {
                            break cand;
                        }
                        idx += 1;
                    };
                    let mut rename = HashMap::new();
                    rename.insert(name.clone(), VirExpr::Var(fresh.clone()));
                    let renamed_body = body.substitute(&rename);
                    let new_body = renamed_body.substitute(&inner_subst);
                    VirExpr::Let {
                        name: fresh,
                        val: Box::new(new_val),
                        body: Box::new(new_body),
                    }
                } else {
                    let new_body = body.substitute(&inner_subst);
                    VirExpr::Let {
                        name: name.clone(),
                        val: Box::new(new_val),
                        body: Box::new(new_body),
                    }
                }
            }
            VirExpr::Field { base, field } => VirExpr::Field {
                base: Box::new(base.substitute(subst)),
                field: field.clone(),
            },
            VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
                base: Box::new(base.substitute(subst)),
                updates: updates
                    .iter()
                    .map(|(f, v)| (f.clone(), v.substitute(subst)))
                    .collect(),
            },
            VirExpr::FnCall { name, args } => VirExpr::FnCall {
                name: name.clone(),
                args: args.iter().map(|a| a.substitute(subst)).collect(),
            },
        }
    }
}

impl fmt::Display for VirExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VirExpr::Int(n) => write!(f, "{n}"),
            VirExpr::Bool(b) => write!(f, "{b}"),
            VirExpr::Unit => write!(f, "()"),
            VirExpr::Var(v) => write!(f, "{v}"),
            VirExpr::Neg(a) => write!(f, "(-{a})"),
            VirExpr::Not(a) => write!(f, "!({a})"),
            VirExpr::Add(a, b) => write!(f, "({a} + {b})"),
            VirExpr::Sub(a, b) => write!(f, "({a} - {b})"),
            VirExpr::Mul(a, b) => write!(f, "({a} * {b})"),
            VirExpr::TDiv(a, b) => write!(f, "({a} / {b})"),
            VirExpr::TMod(a, b) => write!(f, "({a} % {b})"),
            VirExpr::BitAnd(a, b) => write!(f, "({a} & {b})"),
            VirExpr::BitOr(a, b) => write!(f, "({a} | {b})"),
            VirExpr::BitXor(a, b) => write!(f, "({a} ^ {b})"),
            VirExpr::Shl(a, b) => write!(f, "({a} << {b})"),
            VirExpr::Shr(a, b) => write!(f, "({a} >> {b})"),
            VirExpr::Eq(a, b) => write!(f, "({a} == {b})"),
            VirExpr::Ne(a, b) => write!(f, "({a} != {b})"),
            VirExpr::Lt(a, b) => write!(f, "({a} < {b})"),
            VirExpr::Le(a, b) => write!(f, "({a} <= {b})"),
            VirExpr::Gt(a, b) => write!(f, "({a} > {b})"),
            VirExpr::Ge(a, b) => write!(f, "({a} >= {b})"),
            VirExpr::And(a, b) => write!(f, "({a} && {b})"),
            VirExpr::Or(a, b) => write!(f, "({a} || {b})"),
            VirExpr::Implies(a, b) => write!(f, "({a} ==> {b})"),
            VirExpr::Ite(c, t, e) => write!(f, "(if {c} then {t} else {e})"),
            VirExpr::Let { name, val, body } => write!(f, "(let {name} = {val}; {body})"),
            VirExpr::Field { base, field } => write!(f, "{base}.{field}"),
            VirExpr::StructUpdate { base, updates } => {
                write!(f, "({base} with {{ ")?;
                for (i, (k, v)) in updates.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{k}: {v}")?;
                }
                write!(f, " }})")
            }
            VirExpr::FnCall { name, args } => {
                write!(f, "{name}(")?;
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{a}")?;
                }
                write!(f, ")")
            }
            VirExpr::Opaque(tag) => write!(f, "<opaque:{tag}>"),
        }
    }
}

#[derive(Debug, Clone)]
pub enum ObligationKind {
    DivSafe,
    CallRequires { callee: String },
    Decreases { callee: String },
    ExactCast,
    Ensures,
}

#[derive(Debug, Clone)]
pub struct VirObligation {
    pub name: String,
    pub fn_name: String,
    pub kind: ObligationKind,
    pub span: Span,
    pub params: Vec<(String, VirType)>,
    pub assumptions: Vec<VirExpr>,
    pub goal: VirExpr,
}

#[derive(Debug, Clone)]
pub struct VirFnSummary {
    pub name: String,
    pub params: Vec<(String, VirType)>,
    pub ret_binding: String,
    pub ret_ty: VirType,
    pub has_mut_params: bool,
    pub param_refinements: Vec<VirExpr>,
    pub requires: Vec<VirExpr>,
    pub ensures: Vec<VirExpr>,
    pub pure_body: Option<VirExpr>,
}

#[derive(Debug, Clone)]
pub struct VirModule {
    pub name: String,
    pub functions: HashMap<String, VirFnSummary>,
    pub obligations: Vec<VirObligation>,
}

#[derive(Debug, Clone)]
struct DivCheck {
    lhs: VirExpr,
    rhs: VirExpr,
    signed_min: Option<BigInt>,
    guards: Vec<VirExpr>,
    span: Span,
}

#[derive(Debug, Clone)]
struct CallCheck {
    callee: String,
    args: Vec<VirExpr>,
    guards: Vec<VirExpr>,
    span: Span,
}

#[derive(Debug, Clone)]
struct CastCheck {
    expr: VirExpr,
    min: BigInt,
    max: BigInt,
    guards: Vec<VirExpr>,
    span: Span,
}

#[derive(Default)]
struct CheckCollector {
    divs: Vec<DivCheck>,
    calls: Vec<CallCheck>,
    casts: Vec<CastCheck>,
    callees_seen: Vec<(String, Span)>,
}

type CpsCont<'c> = dyn Fn(VirExpr, &HashMap<String, VirExpr>) -> VirExpr + 'c;
type EnvCont<'c> = dyn Fn(&HashMap<String, VirExpr>) -> VirExpr + 'c;

struct FnEntry<'a> {
    decl: &'a FnDecl,
    full_name: String,
    owner_ty: Option<&'a TypeExpr>,
}

pub struct VirLowerer<'a> {
    checked: &'a CheckedProgram,
    refinements: HashMap<String, Expr>,
    structs: HashMap<String, StructDecl>,
    consts: HashMap<String, (TypeExpr, Expr)>,
    known_modules: HashSet<String>,
    fn_summaries: HashMap<String, VirFnSummary>,
    fn_param_info: HashMap<String, Vec<(String, ParamMode, Option<Expr>)>>,
    fn_decreases: HashMap<String, Vec<VirExpr>>,
    tmp_counter: Cell<usize>,
}

impl<'a> VirLowerer<'a> {
    pub fn new(checked: &'a CheckedProgram) -> Self {
        let mut refinements = HashMap::new();
        let mut structs = HashMap::new();
        let mut consts = HashMap::new();
        let mut known_modules = HashSet::new();

        if let Some(m) = &checked.program.module {
            known_modules.insert(m.clone());
        }
        for p in &checked.imported_programs {
            if let Some(m) = &p.module {
                known_modules.insert(m.clone());
            }
        }
        for alias in checked.import_aliases.keys() {
            known_modules.insert(alias.clone());
        }
        for target in checked.import_aliases.values() {
            known_modules.insert(target.clone());
        }

        fn collect_decls(
            items: &[Item],
            refinements: &mut HashMap<String, Expr>,
            structs: &mut HashMap<String, StructDecl>,
            consts: &mut HashMap<String, (TypeExpr, Expr)>,
            known_modules: &mut HashSet<String>,
        ) {
            for item in items {
                match &item.kind {
                    ItemKind::Module(m) => {
                        known_modules.insert(m.name.clone());
                        collect_decls(&m.items, refinements, structs, consts, known_modules);
                    }
                    ItemKind::TypeAlias(ta) => {
                        if let Some(pred) = &ta.refinement {
                            refinements.insert(ta.name.clone(), pred.clone());
                        }
                    }
                    ItemKind::Struct(st) => {
                        structs.insert(st.name.clone(), st.clone());
                    }
                    ItemKind::Const(c) => {
                        consts.insert(c.name.clone(), (c.ty.clone(), c.value.clone()));
                    }
                    _ => {}
                }
            }
        }

        for p in &checked.imported_programs {
            collect_decls(
                &p.items,
                &mut refinements,
                &mut structs,
                &mut consts,
                &mut known_modules,
            );
        }
        collect_decls(
            &checked.program.items,
            &mut refinements,
            &mut structs,
            &mut consts,
            &mut known_modules,
        );

        Self {
            checked,
            refinements,
            structs,
            consts,
            known_modules,
            fn_summaries: HashMap::new(),
            fn_param_info: HashMap::new(),
            fn_decreases: HashMap::new(),
            tmp_counter: Cell::new(0),
        }
    }

    fn collect_fn_entries<'b>(items: &'b [Item], out: &mut Vec<FnEntry<'b>>) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => Self::collect_fn_entries(&m.items, out),
                ItemKind::Fn(f) => out.push(FnEntry {
                    decl: f,
                    full_name: f.name.clone(),
                    owner_ty: None,
                }),
                ItemKind::Impl(im) => {
                    let target = format_type_owner(&im.target_ty);
                    for m in &im.methods {
                        out.push(FnEntry {
                            decl: m,
                            full_name: format!("{target}.{}", m.name),
                            owner_ty: Some(&im.target_ty),
                        });
                    }
                }
                ItemKind::Extend(ex) => {
                    let target = format_type_owner(&ex.target_ty);
                    for m in &ex.methods {
                        out.push(FnEntry {
                            decl: m,
                            full_name: format!("{target}.{}", m.name),
                            owner_ty: Some(&ex.target_ty),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    pub fn lower_module(&mut self, module: &str) -> Result<VirModule, Vec<Diagnostic>> {
        let mut all_entries: Vec<FnEntry<'a>> = Vec::new();
        for p in &self.checked.imported_programs {
            Self::collect_fn_entries(&p.items, &mut all_entries);
        }
        let local_start = all_entries.len();
        Self::collect_fn_entries(&self.checked.program.items, &mut all_entries);

        // Pass 1: build summaries for all verified/total functions (and contracted/trusted fns for call-site requires)
        for entry in &all_entries {
            let f = entry.decl;
            let is_verifiable = (f.modifiers.is_verified || f.modifiers.is_total)
                && f.modifiers.trusted_reason.is_none();
            let is_trusted_contracted = f.modifiers.trusted_reason.is_some()
                && (!f.contracts.is_empty() || self.has_refined_params(f));
            let has_requires = f
                .contracts
                .iter()
                .any(|c| matches!(c.kind, ContractKind::Requires))
                || self.has_refined_params(f);

            if is_verifiable || is_trusted_contracted || has_requires {
                let (summary, param_info, decreases) = self.build_fn_summary(
                    entry,
                    is_verifiable,
                    is_verifiable || is_trusted_contracted,
                );
                self.fn_summaries.insert(entry.full_name.clone(), summary);
                self.fn_param_info
                    .insert(entry.full_name.clone(), param_info);
                if !decreases.is_empty() {
                    self.fn_decreases.insert(entry.full_name.clone(), decreases);
                }
            }
        }

        // Pass 2: collect all proof obligations for local verified/total functions with bodies
        let mut obligations = Vec::new();
        let mut call_graph: HashMap<String, Vec<(String, Span)>> = HashMap::new();
        let mut diagnostics = Vec::new();

        for entry in &all_entries[local_start..] {
            let f = entry.decl;
            if (f.modifiers.is_verified || f.modifiers.is_total)
                && f.modifiers.trusted_reason.is_none()
                && f.body.is_some()
            {
                let callees = self.collect_fn_obligations(entry, &mut obligations)?;
                call_graph.insert(entry.full_name.clone(), callees);
            }
        }

        // Check for unguarded recursion / mutual recursion cycles among verified functions
        for (fn_name, callees) in &call_graph {
            let has_decreases = self
                .fn_decreases
                .get(fn_name)
                .map(|d| !d.is_empty())
                .unwrap_or(false);
            for (callee, span) in callees {
                if callee == fn_name {
                    if !has_decreases {
                        diagnostics.push(Diagnostic::new(
                            format!(
                                "recursive verified/total function `{fn_name}` requires a `decreases` termination measure"
                            ),
                            *span,
                        ));
                    }
                } else if can_reach(&call_graph, callee, fn_name, &mut HashSet::new()) {
                    diagnostics.push(Diagnostic::new(
                        format!(
                            "mutually recursive verified/total cycle between `{fn_name}` and `{callee}` lacks a termination proof"
                        ),
                        *span,
                    ));
                }
            }
        }

        if !diagnostics.is_empty() {
            return Err(diagnostics);
        }

        Ok(VirModule {
            name: module.to_string(),
            functions: self.fn_summaries.clone(),
            obligations,
        })
    }

    fn has_refined_params(&self, f: &FnDecl) -> bool {
        f.params.iter().any(|p| match p {
            Param::Regular { ty, .. } => {
                let name = self.resolve_type_name(ty);
                self.refinements.contains_key(&name)
            }
            _ => false,
        })
    }

    fn fresh_tmp(&self, prefix: &str) -> String {
        let id = self.tmp_counter.get();
        self.tmp_counter.set(id + 1);
        format!("__{prefix}_{id}")
    }

    fn opaque_bool(&self, prefix: &str) -> VirExpr {
        VirExpr::eq(VirExpr::Opaque(self.fresh_tmp(prefix)), VirExpr::int(1))
    }

    fn resolve_type_name(&self, ty: &TypeExpr) -> String {
        match &ty.kind {
            TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
            TypeKind::Mut(inner) => self.resolve_type_name(inner),
            _ => String::new(),
        }
    }

    fn resolve_type_expr_to_ty(&self, ty: &TypeExpr) -> Option<Ty> {
        let name = self.resolve_type_name(ty);
        if name.is_empty() {
            return None;
        }
        match name.as_str() {
            "Int" | "Int64" | "ISize" => Some(Ty::Int64),
            "Int32" => Some(Ty::Int32),
            "Int16" => Some(Ty::Int16),
            "Int8" => Some(Ty::Int8),
            "UInt" | "UInt64" | "Size" | "USize" => Some(Ty::UInt64),
            "UInt32" => Some(Ty::UInt32),
            "UInt16" => Some(Ty::UInt16),
            "UInt8" => Some(Ty::UInt8),
            "Bool" => Some(Ty::Bool),
            "Unit" => Some(Ty::Unit),
            "Float64" => Some(Ty::Float64),
            "Float32" => Some(Ty::Float32),
            _ if self.structs.contains_key(&name) => Some(Ty::Struct {
                name,
                is_view: false,
            }),
            _ => self.checked.type_aliases.get(&name).cloned(),
        }
    }

    fn vir_type(&self, ty: &TypeExpr) -> VirType {
        let name = self.resolve_type_name(ty);
        match name.as_str() {
            "Bool" => VirType::Bool,
            "Unit" => VirType::Unit,
            _ if self.structs.contains_key(&name) => VirType::Struct(name),
            _ => {
                if let Some(aliased) = self.checked.type_aliases.get(&name) {
                    match aliased.base_ty() {
                        Ty::Bool => VirType::Bool,
                        Ty::Unit => VirType::Unit,
                        Ty::Struct { name: sn, .. } => VirType::Struct(sn.clone()),
                        _ => VirType::Int,
                    }
                } else {
                    VirType::Int
                }
            }
        }
    }

    fn int_bounds_for_ty(ty: &Ty, var_expr: &VirExpr) -> Option<VirExpr> {
        let (lo, hi) = match ty {
            Ty::UInt64 => (BigInt::zero(), u64_max()),
            Ty::Int64 => (i64_min(), i64_max()),
            Ty::UInt32 => (BigInt::zero(), BigInt::from_u64(u32::MAX as u64)),
            Ty::Int32 => (
                BigInt::from_i64(i32::MIN as i64),
                BigInt::from_i64(i32::MAX as i64),
            ),
            Ty::UInt16 => (BigInt::zero(), BigInt::from_i64(u16::MAX as i64)),
            Ty::Int16 => (
                BigInt::from_i64(i16::MIN as i64),
                BigInt::from_i64(i16::MAX as i64),
            ),
            Ty::UInt8 => (BigInt::zero(), BigInt::from_i64(255)),
            Ty::Int8 => (BigInt::from_i64(-128), BigInt::from_i64(127)),
            _ => return None,
        };
        Some(VirExpr::and(
            VirExpr::le(VirExpr::Int(lo), var_expr.clone()),
            VirExpr::le(var_expr.clone(), VirExpr::Int(hi)),
        ))
    }

    fn signed_min_for_ty(ty: &Ty) -> Option<BigInt> {
        match ty.base_ty() {
            Ty::Int8 => Some(BigInt::from_i64(i8::MIN as i64)),
            Ty::Int16 => Some(BigInt::from_i64(i16::MIN as i64)),
            Ty::Int32 => Some(BigInt::from_i64(i32::MIN as i64)),
            Ty::Int64 => Some(i64_min()),
            Ty::UInt8 | Ty::UInt16 | Ty::UInt32 | Ty::UInt64 => None,
            _ => Some(i64_min()),
        }
    }

    fn is_unsigned_ty(ty: &Ty) -> bool {
        matches!(
            ty.base_ty(),
            Ty::UInt8 | Ty::UInt16 | Ty::UInt32 | Ty::UInt64
        )
    }

    fn collect_refinement_preds(
        &self,
        raw_name: &str,
        var_expr: &VirExpr,
        out: &mut Vec<VirExpr>,
        visited: &mut HashSet<String>,
    ) {
        if !visited.insert(raw_name.to_string()) {
            return;
        }
        if let Some(Ty::Refined { base, .. }) = self.checked.type_aliases.get(raw_name) {
            if let Ty::Refined {
                name: inner_name, ..
            } = base.as_ref()
            {
                self.collect_refinement_preds(inner_name, var_expr, out, visited);
            }
        }
        if let Some(pred) = self.refinements.get(raw_name) {
            let pred_vir = self.lower_expr_internal(pred, Some(var_expr), &HashMap::new(), &HashMap::new());
            out.push(pred_vir);
        }
    }

    fn type_bounds_for(&self, var_expr: &VirExpr, ty: &TypeExpr) -> Vec<VirExpr> {
        let mut out = Vec::new();
        let mut visited_structs = HashSet::new();
        self.type_bounds_for_rec(var_expr, ty, &mut out, &mut visited_structs);
        out
    }

    fn type_bounds_for_rec(
        &self,
        var_expr: &VirExpr,
        ty: &TypeExpr,
        out: &mut Vec<VirExpr>,
        visited_structs: &mut HashSet<String>,
    ) {
        let raw_name = self.resolve_type_name(ty);
        if raw_name.is_empty() {
            return;
        }
        if let Some(resolved) = self.resolve_type_expr_to_ty(ty) {
            if let Some(b) = Self::int_bounds_for_ty(resolved.base_ty(), var_expr) {
                out.push(b);
            }
        }
        // Emit refinement predicate chain if refined
        if self.refinements.contains_key(&raw_name) {
            self.collect_refinement_preds(&raw_name, var_expr, out, &mut HashSet::new());
        }
        // Emit field bounds for struct parameters (with cycle guard)
        if let Some(st) = self.structs.get(&raw_name) {
            if visited_structs.insert(raw_name.clone()) {
                for field in &st.fields {
                    let fexpr = VirExpr::Field {
                        base: Box::new(var_expr.clone()),
                        field: field.name.clone(),
                    };
                    self.type_bounds_for_rec(&fexpr, &field.ty, out, visited_structs);
                }
                visited_structs.remove(&raw_name);
            }
        }
    }

    fn infer_expr_ty(&self, expr: &Expr, var_types: &HashMap<String, Ty>) -> Option<Ty> {
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                let s = raw.trim();
                if s.ends_with("_i8") {
                    Some(Ty::Int8)
                } else if s.ends_with("_i16") {
                    Some(Ty::Int16)
                } else if s.ends_with("_i32") {
                    Some(Ty::Int32)
                } else if s.ends_with("_i64") || s.ends_with("_isize") {
                    Some(Ty::Int64)
                } else if s.ends_with("_u8") {
                    Some(Ty::UInt8)
                } else if s.ends_with("_u16") {
                    Some(Ty::UInt16)
                } else if s.ends_with("_u32") {
                    Some(Ty::UInt32)
                } else if s.ends_with("_u64") || s.ends_with("_usize") || s.ends_with("_size") {
                    Some(Ty::UInt64)
                } else {
                    None
                }
            }
            ExprKind::BoolLit(_) => Some(Ty::Bool),
            ExprKind::Ident(name) => {
                if let Some(t) = var_types.get(name) {
                    return Some(t.clone());
                }
                if let Some((cty, _)) = self.consts.get(name) {
                    return self.resolve_type_expr_to_ty(cty);
                }
                None
            }
            ExprKind::FieldRef(field) => {
                if let Some(Ty::Struct { name, .. }) = var_types.get("self").map(|t| t.base_ty()) {
                    if let Some(st) = self.structs.get(name) {
                        if let Some(fd) = st.fields.iter().find(|f| f.name == *field) {
                            return self.resolve_type_expr_to_ty(&fd.ty);
                        }
                    }
                }
                None
            }
            ExprKind::FieldAccess { base, field, .. } => {
                match field.as_str() {
                    "to_u64" | "to_u64_exact" | "to_usize" | "to_size" | "size" | "len" => {
                        return Some(Ty::UInt64);
                    }
                    "to_u32" => return Some(Ty::UInt32),
                    "to_u16" => return Some(Ty::UInt16),
                    "to_u8" => return Some(Ty::UInt8),
                    "to_i64" | "to_int" => return Some(Ty::Int64),
                    "to_i32" => return Some(Ty::Int32),
                    "to_i16" => return Some(Ty::Int16),
                    "to_i8" => return Some(Ty::Int8),
                    _ => {}
                }
                if let Some(bty) = self.infer_expr_ty(base, var_types) {
                    if let Ty::Struct { name, .. } = bty.base_ty() {
                        if let Some(st) = self.structs.get(name) {
                            if let Some(fd) = st.fields.iter().find(|f| f.name == *field) {
                                return self.resolve_type_expr_to_ty(&fd.ty);
                            }
                        }
                    }
                }
                None
            }
            ExprKind::Unary {
                op: UnaryOp::Neg | UnaryOp::Take | UnaryOp::Mut,
                expr: inner,
            } => self.infer_expr_ty(inner, var_types),
            ExprKind::Unary { op: UnaryOp::Not, .. } => Some(Ty::Bool),
            ExprKind::Binary { op, left, right } => match op {
                BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::Div
                | BinOp::Rem
                | BinOp::BitAnd
                | BinOp::BitOr
                | BinOp::BitXor
                | BinOp::Shl
                | BinOp::Shr => self
                    .infer_expr_ty(left, var_types)
                    .or_else(|| self.infer_expr_ty(right, var_types)),
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or
                | BinOp::Implies
                | BinOp::In => Some(Ty::Bool),
                BinOp::Coalesce => self.infer_expr_ty(right, var_types),
            },
            ExprKind::Call { callee, .. } => {
                if let Some((cname, _)) =
                    self.resolve_verified_callee(callee, None, &HashMap::new(), var_types)
                {
                    if let Some(sig) = self.checked.functions.get(&cname) {
                        return Some(sig.ret.clone());
                    }
                    if let Some((st, meth)) = cname.split_once('.') {
                        if let Some(sig) = self
                            .checked
                            .methods
                            .get(&(st.to_string(), meth.to_string()))
                        {
                            return Some(sig.ret.clone());
                        }
                    }
                }
                if let ExprKind::Ident(name) = &callee.kind {
                    if let Some(sig) = self.checked.functions.get(name) {
                        return Some(sig.ret.clone());
                    }
                }
                None
            }
            ExprKind::If {
                then_branch,
                else_branch,
                ..
            } => self
                .infer_block_ty(then_branch, var_types)
                .or_else(|| else_branch.as_deref().and_then(|eb| self.infer_block_ty(eb, var_types))),
            ExprKind::Match { arms, .. } => arms
                .iter()
                .find_map(|arm| self.infer_block_ty(&arm.body, var_types)),
            _ => None,
        }
    }

    fn infer_block_ty(&self, stmts: &[Stmt], var_types: &HashMap<String, Ty>) -> Option<Ty> {
        match stmts.last()?.kind {
            StmtKind::Expr(ref e) => self.infer_expr_ty(e, var_types),
            StmtKind::Return {
                value: Some(ref e), ..
            } => self.infer_expr_ty(e, var_types),
            _ => None,
        }
    }

    fn build_fn_summary(
        &self,
        entry: &FnEntry<'a>,
        include_pure_body: bool,
        include_ensures: bool,
    ) -> (
        VirFnSummary,
        Vec<(String, ParamMode, Option<Expr>)>,
        Vec<VirExpr>,
    ) {
        let f = entry.decl;
        let mut params = Vec::new();
        let mut param_info = Vec::new();
        let mut mut_params = Vec::new();
        let mut param_refinements = Vec::new();
        let mut init_env = HashMap::new();
        let mut var_types = HashMap::new();

        if let Some(owner_ty) = entry.owner_ty {
            let vty = self.vir_type(owner_ty);
            params.push(("self".to_string(), vty));
            let self_mut = f.name.ends_with('!') || body_mutates_field_ref(f.body.as_ref());
            let mode = if self_mut {
                ParamMode::Mut
            } else {
                ParamMode::Borrow
            };
            param_info.push(("self".to_string(), mode, None));
            if self_mut {
                mut_params.push("self".to_string());
            }
            init_env.insert("self".to_string(), VirExpr::Var("self".to_string()));
            let st_ty = self
                .resolve_type_expr_to_ty(owner_ty)
                .unwrap_or(Ty::Unknown);
            var_types.insert("self".to_string(), st_ty);
        }

        for p in &f.params {
            if let Param::Regular {
                mode,
                name,
                ty,
                default,
                ..
            } = p
            {
                let vty = self.vir_type(ty);
                params.push((name.clone(), vty));
                param_info.push((name.clone(), *mode, default.clone()));
                init_env.insert(name.clone(), VirExpr::Var(name.clone()));
                let p_ty = self.resolve_type_expr_to_ty(ty).unwrap_or(Ty::Unknown);
                var_types.insert(name.clone(), p_ty);
                if *mode == ParamMode::Mut {
                    mut_params.push(name.clone());
                }
                let raw_name = self.resolve_type_name(ty);
                if self.refinements.contains_key(&raw_name) {
                    self.collect_refinement_preds(
                        &raw_name,
                        &VirExpr::Var(name.clone()),
                        &mut param_refinements,
                        &mut HashSet::new(),
                    );
                }
            }
        }

        let ret_binding = f
            .ret
            .as_ref()
            .and_then(|r| r.binding.clone())
            .unwrap_or_else(|| "result".to_string());
        let ret_ty = f
            .ret
            .as_ref()
            .map(|r| self.vir_type(&r.ty))
            .unwrap_or(VirType::Unit);

        let requires: Vec<VirExpr> = f
            .contracts
            .iter()
            .filter(|c| matches!(c.kind, ContractKind::Requires))
            .map(|c| self.lower_expr_internal(&c.expr, None, &init_env, &var_types))
            .collect();

        let has_mut_params = !mut_params.is_empty();
        // Never expose `ensures` containing `mut` param post-state in `VirFnSummary`,
        // because `solver.rs` instantiates `ensures` with a single argument per param
        // (which would turn `x == old(x) + 1` into the contradictory `x == x + 1`!).
        let mut ensures: Vec<VirExpr> = if include_ensures && !has_mut_params {
            f.contracts
                .iter()
                .filter(|c| matches!(c.kind, ContractKind::Ensures))
                .map(|c| self.lower_expr_internal(&c.expr, None, &init_env, &var_types))
                .collect()
        } else {
            Vec::new()
        };

        // Include refined return type predicate(s) in ensures
        if include_ensures && !has_mut_params {
            if let Some(ret_spec) = &f.ret {
                let raw_ret = self.resolve_type_name(&ret_spec.ty);
                if self.refinements.contains_key(&raw_ret) {
                    self.collect_refinement_preds(
                        &raw_ret,
                        &VirExpr::Var(ret_binding.clone()),
                        &mut ensures,
                        &mut HashSet::new(),
                    );
                }
            }
        }

        let decreases: Vec<VirExpr> = f
            .contracts
            .iter()
            .filter(|c| matches!(c.kind, ContractKind::Decreases))
            .map(|c| self.lower_expr_internal(&c.expr, None, &init_env, &var_types))
            .collect();

        let pure_body = if include_pure_body && mut_params.is_empty() {
            f.body.as_ref().map(|b| {
                self.lower_fn_body_cps(
                    b,
                    &init_env,
                    &var_types,
                    &|val, _| val,
                    &|val, _| val,
                )
            })
        } else {
            None
        };

        let summary = VirFnSummary {
            name: entry.full_name.clone(),
            params,
            ret_binding,
            ret_ty,
            has_mut_params: !mut_params.is_empty(),
            param_refinements,
            requires,
            ensures,
            pure_body,
        };
        (summary, param_info, decreases)
    }

    fn collect_fn_obligations(
        &self,
        entry: &FnEntry<'a>,
        out: &mut Vec<VirObligation>,
    ) -> Result<Vec<(String, Span)>, Vec<Diagnostic>> {
        let f = entry.decl;
        let fn_name = &entry.full_name;
        let mut params = Vec::new();
        let mut hyps = Vec::new();
        let mut mut_params = Vec::new();
        let mut init_env = HashMap::new();
        let mut var_types = HashMap::new();

        if let Some(owner_ty) = entry.owner_ty {
            let vty = self.vir_type(owner_ty);
            params.push(("self".to_string(), vty));
            let self_mut = f.name.ends_with('!') || body_mutates_field_ref(f.body.as_ref());
            if self_mut {
                mut_params.push("self".to_string());
            }
            let var_expr = VirExpr::Var("self".to_string());
            init_env.insert("self".to_string(), var_expr.clone());
            let st_ty = self
                .resolve_type_expr_to_ty(owner_ty)
                .unwrap_or(Ty::Unknown);
            var_types.insert("self".to_string(), st_ty);
            hyps.extend(self.type_bounds_for(&var_expr, owner_ty));
        }

        for p in &f.params {
            if let Param::Regular { mode, name, ty, .. } = p {
                let vty = self.vir_type(ty);
                params.push((name.clone(), vty));
                if *mode == ParamMode::Mut {
                    mut_params.push(name.clone());
                }
                let var_expr = VirExpr::Var(name.clone());
                init_env.insert(name.clone(), var_expr.clone());
                let p_ty = self.resolve_type_expr_to_ty(ty).unwrap_or(Ty::Unknown);
                var_types.insert(name.clone(), p_ty);
                hyps.extend(self.type_bounds_for(&var_expr, ty));
            }
        }

        // Collect `requires` clauses
        for c in &f.contracts {
            if matches!(c.kind, ContractKind::Requires) {
                hyps.push(self.lower_expr_internal(&c.expr, None, &init_env, &var_types));
            }
        }

        // Collect division safety, call-site requires, and exact cast checks inside body
        let mut collector = CheckCollector::default();
        if let Some(body) = &f.body {
            let mut check_env = init_env.clone();
            let mut check_types = var_types.clone();
            let mut guards = Vec::new();
            match body {
                FnBody::Expr(e) => {
                    self.collect_body_checks(
                        e,
                        &mut guards,
                        &mut check_env,
                        &mut check_types,
                        &mut collector,
                    );
                }
                FnBody::Block(stmts) => {
                    let _ = self.collect_body_checks_block(
                        stmts,
                        &mut guards,
                        &mut check_env,
                        &mut check_types,
                        &mut collector,
                    );
                }
            }
        }

        // 1. Division safety obligations: (rhs != 0) && !(lhs == MIN && rhs == -1)
        for (i, dc) in collector.divs.into_iter().enumerate() {
            let mut all_assumptions = hyps.clone();
            all_assumptions.extend(dc.guards);
            let goal = match dc.signed_min {
                Some(min_val) => VirExpr::and(
                    VirExpr::ne(dc.rhs.clone(), VirExpr::int(0)),
                    VirExpr::not(VirExpr::and(
                        VirExpr::eq(dc.lhs, VirExpr::Int(min_val)),
                        VirExpr::eq(dc.rhs, VirExpr::int(-1)),
                    )),
                ),
                None => VirExpr::ne(dc.rhs, VirExpr::int(0)),
            };
            out.push(VirObligation {
                name: format!("{fn_name}_div_safe_{i}"),
                fn_name: fn_name.clone(),
                kind: ObligationKind::DivSafe,
                span: dc.span,
                params: params.clone(),
                assumptions: all_assumptions,
                goal,
            });
        }

        // 2. Call-site requires (and recursive decreases) obligations
        let mut call_idx = 0usize;
        let mut dec_idx = 0usize;
        for cc in collector.calls {
            if let Some(summary) = self.fn_summaries.get(&cc.callee) {
                if summary.params.len() == cc.args.len() {
                    let mut subst = HashMap::new();
                    for ((pname, _), arg_expr) in summary.params.iter().zip(cc.args.iter()) {
                        subst.insert(pname.clone(), arg_expr.clone());
                    }
                    for req in summary
                        .param_refinements
                        .iter()
                        .chain(summary.requires.iter())
                    {
                        let mut all_assumptions = hyps.clone();
                        all_assumptions.extend(cc.guards.clone());
                        let goal = req.substitute(&subst);
                        out.push(VirObligation {
                            name: format!("{fn_name}_call_req_{}_{call_idx}", cc.callee),
                            fn_name: fn_name.clone(),
                            kind: ObligationKind::CallRequires {
                                callee: cc.callee.clone(),
                            },
                            span: cc.span,
                            params: params.clone(),
                            assumptions: all_assumptions,
                            goal,
                        });
                        call_idx += 1;
                    }
                    // If self-recursive with `decreases` measures, prove strict well-founded decrease
                    if cc.callee == *fn_name {
                        if let Some(measures) = self.fn_decreases.get(fn_name) {
                            for m in measures {
                                let m_call = m.substitute(&subst);
                                let mut all_assumptions = hyps.clone();
                                all_assumptions.extend(cc.guards.clone());
                                let goal = VirExpr::and(
                                    VirExpr::le(VirExpr::int(0), m_call.clone()),
                                    VirExpr::lt(m_call, m.clone()),
                                );
                                out.push(VirObligation {
                                    name: format!("{fn_name}_decreases_{dec_idx}"),
                                    fn_name: fn_name.clone(),
                                    kind: ObligationKind::Decreases {
                                        callee: cc.callee.clone(),
                                    },
                                    span: cc.span,
                                    params: params.clone(),
                                    assumptions: all_assumptions,
                                    goal,
                                });
                                dec_idx += 1;
                            }
                        }
                    }
                }
            }
        }

        // 2b. Exact cast bounds obligations (e.g. `.to_u64_exact`)
        for (i, cast) in collector.casts.into_iter().enumerate() {
            let mut all_assumptions = hyps.clone();
            all_assumptions.extend(cast.guards);
            let goal = VirExpr::and(
                VirExpr::le(VirExpr::Int(cast.min), cast.expr.clone()),
                VirExpr::le(cast.expr, VirExpr::Int(cast.max)),
            );
            out.push(VirObligation {
                name: format!("{fn_name}_exact_cast_{i}"),
                fn_name: fn_name.clone(),
                kind: ObligationKind::ExactCast,
                span: cast.span,
                params: params.clone(),
                assumptions: all_assumptions,
                goal,
            });
        }

        // 3. Postcondition (`ensures`) and refined return type obligations
        let ensures_clauses: Vec<&ContractClause> = f
            .contracts
            .iter()
            .filter(|c| matches!(c.kind, ContractKind::Ensures))
            .collect();

        let ret_binding = f
            .ret
            .as_ref()
            .and_then(|r| r.binding.clone())
            .unwrap_or_else(|| "result".to_string());

        let mut ret_refinement_preds: Vec<VirExpr> = Vec::new();
        if let Some(ret_spec) = &f.ret {
            let raw_ret = self.resolve_type_name(&ret_spec.ty);
            if self.refinements.contains_key(&raw_ret) {
                self.collect_refinement_preds(
                    &raw_ret,
                    &VirExpr::Var(ret_binding.clone()),
                    &mut ret_refinement_preds,
                    &mut HashSet::new(),
                );
            }
        }

        if !ensures_clauses.is_empty() || !ret_refinement_preds.is_empty() {
            let body = f.body.as_ref().unwrap();
            let mut_set: HashSet<String> = mut_params.iter().cloned().collect();

            for (ei, c) in ensures_clauses.iter().enumerate() {
                let eval_ensures = |ret_val: VirExpr, post_env: &HashMap<String, VirExpr>| {
                    let mut ensures_env = init_env.clone();
                    for mp in &mut_set {
                        if let Some(v) = post_env.get(mp) {
                            ensures_env.insert(mp.clone(), v.clone());
                        }
                    }
                    ensures_env.insert(ret_binding.clone(), ret_val);
                    self.lower_expr_internal(&c.expr, None, &ensures_env, &var_types)
                };
                let goal = self.lower_fn_body_cps(
                    body,
                    &init_env,
                    &var_types,
                    &eval_ensures,
                    &eval_ensures,
                );
                out.push(VirObligation {
                    name: format!("{fn_name}_ensures_{ei}"),
                    fn_name: fn_name.clone(),
                    kind: ObligationKind::Ensures,
                    span: c.span,
                    params: params.clone(),
                    assumptions: hyps.clone(),
                    goal,
                });
            }

            let ret_span = f.ret.as_ref().map(|r| r.ty.span).unwrap_or(f.span);
            for (ri, pred) in ret_refinement_preds.iter().enumerate() {
                let eval_ret_ref = |ret_val: VirExpr, _post_env: &HashMap<String, VirExpr>| {
                    let mut subst = HashMap::new();
                    subst.insert(ret_binding.clone(), ret_val);
                    pred.substitute(&subst)
                };
                let goal = self.lower_fn_body_cps(
                    body,
                    &init_env,
                    &var_types,
                    &eval_ret_ref,
                    &eval_ret_ref,
                );
                out.push(VirObligation {
                    name: format!("{fn_name}_ret_refinement_{ri}"),
                    fn_name: fn_name.clone(),
                    kind: ObligationKind::Ensures,
                    span: ret_span,
                    params: params.clone(),
                    assumptions: hyps.clone(),
                    goal,
                });
            }
        }

        Ok(collector.callees_seen)
    }

    fn lower_fn_body_cps(
        &self,
        body: &FnBody,
        init_env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        match body {
            FnBody::Expr(e) => {
                let single = [Stmt {
                    kind: StmtKind::Expr(e.clone()),
                    span: e.span,
                }];
                self.lower_stmts_cps(
                    &single,
                    init_env,
                    var_types,
                    &VirExpr::Unit,
                    on_return,
                    on_fallthrough,
                )
            }
            FnBody::Block(stmts) => self.lower_stmts_cps(
                stmts,
                init_env,
                var_types,
                &VirExpr::Unit,
                on_return,
                on_fallthrough,
            ),
        }
    }

    fn bind_ssa<F>(
        &self,
        name: &str,
        val: VirExpr,
        env: &HashMap<String, VirExpr>,
        cont: F,
    ) -> VirExpr
    where
        F: FnOnce(&HashMap<String, VirExpr>) -> VirExpr,
    {
        let mut next_env = env.clone();
        if is_cheap_vir(&val) || is_struct_vir(&val) {
            next_env.insert(name.to_string(), val);
            cont(&next_env)
        } else {
            let ssa = self.fresh_tmp("let");
            next_env.insert(name.to_string(), VirExpr::Var(ssa.clone()));
            let body = cont(&next_env);
            VirExpr::Let {
                name: ssa,
                val: Box::new(val),
                body: Box::new(body),
            }
        }
    }

    fn lower_stmts_cps(
        &self,
        stmts: &[Stmt],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        let Some((first, rest)) = stmts.split_first() else {
            return on_fallthrough(default_val.clone(), env);
        };
        let is_last = rest.is_empty();
        match &first.kind {
            StmtKind::TypedLet { name, ty, value } => {
                let mut next_types = var_types.clone();
                if let Some(t) = self
                    .resolve_type_expr_to_ty(ty)
                    .or_else(|| self.infer_expr_ty(value, var_types))
                {
                    next_types.insert(name.clone(), t);
                }
                self.lower_value_then(
                    value,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    &|val, after_env| {
                        self.bind_ssa(name, val, after_env, |bound_env| {
                            self.lower_stmts_cps(
                                rest,
                                bound_env,
                                &next_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                            )
                        })
                    },
                )
            }
            StmtKind::Assign { target, op, value } => {
                let mut next_types = var_types.clone();
                if let AssignTarget::Expr(Expr {
                    kind: ExprKind::Ident(name),
                    ..
                }) = target
                {
                    if !next_types.contains_key(name) {
                        if let Some(t) = self.infer_expr_ty(value, var_types) {
                            next_types.insert(name.clone(), t);
                        }
                    }
                }
                self.lower_value_then(
                    value,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    &|rhs, after_env| {
                        self.apply_assign_cps(
                            target,
                            *op,
                            value,
                            rhs,
                            after_env,
                            &next_types,
                            rest,
                            default_val,
                            on_return,
                            on_fallthrough,
                        )
                    },
                )
            }
            StmtKind::Return { value, guard } => {
                let emit_ret = |ret_env: &HashMap<String, VirExpr>| match value {
                    Some(e) => self.lower_value_then(
                        e,
                        ret_env,
                        var_types,
                        default_val,
                        on_return,
                        &|v, e2| on_return(v, e2),
                    ),
                    None => on_return(default_val.clone(), ret_env),
                };
                match guard {
                    None => emit_ret(env),
                    Some(PostfixGuard::If(cond)) => {
                        let c = self.lower_expr_internal(cond, None, env, var_types);
                        let mut post_cond_env = env.clone();
                        self.havoc_mut_calls_in_expr(cond, &mut post_cond_env);
                        let then_v = emit_ret(&post_cond_env);
                        let else_v = self.lower_stmts_cps(
                            rest,
                            &post_cond_env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                        );
                        VirExpr::ite(c, then_v, else_v)
                    }
                    Some(PostfixGuard::Unless(cond)) => {
                        let c = self.lower_expr_internal(cond, None, env, var_types);
                        let mut post_cond_env = env.clone();
                        self.havoc_mut_calls_in_expr(cond, &mut post_cond_env);
                        let then_v = emit_ret(&post_cond_env);
                        let else_v = self.lower_stmts_cps(
                            rest,
                            &post_cond_env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                        );
                        VirExpr::ite(VirExpr::not(c), then_v, else_v)
                    }
                }
            }
            StmtKind::Expr(e) => {
                if is_last {
                    self.lower_value_then(e, env, var_types, default_val, on_return, on_fallthrough)
                } else {
                    self.lower_stmt_expr_nonlast(
                        e,
                        rest,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                    )
                }
            }
            StmtKind::While { cond, body, .. } => {
                let mut modified = HashSet::new();
                collect_modified_vars_in_expr(cond, &mut modified);
                collect_modified_vars_in_stmts(body, &mut modified);
                let mut next_env = env.clone();
                for v in &modified {
                    next_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))));
                }
                let cont = self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                );
                if stmts_can_return(body) || expr_can_return(cond) {
                    let ret_val = VirExpr::Opaque(self.fresh_tmp("loop_ret"));
                    VirExpr::ite(
                        self.opaque_bool("while_ret"),
                        on_return(ret_val, &next_env),
                        cont,
                    )
                } else {
                    cont
                }
            }
            StmtKind::For { iter, body, .. } => {
                let mut modified = HashSet::new();
                collect_modified_vars_in_expr(iter, &mut modified);
                collect_modified_vars_in_stmts(body, &mut modified);
                let mut next_env = env.clone();
                for v in &modified {
                    next_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))));
                }
                let cont = self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                );
                if stmts_can_return(body) || expr_can_return(iter) {
                    let ret_val = VirExpr::Opaque(self.fresh_tmp("for_ret"));
                    VirExpr::ite(
                        self.opaque_bool("for_ret"),
                        on_return(ret_val, &next_env),
                        cont,
                    )
                } else {
                    cont
                }
            }
            StmtKind::Defer(body) => {
                let mut modified = HashSet::new();
                collect_modified_vars_in_stmts(body, &mut modified);
                if modified.is_empty() {
                    self.lower_stmts_cps(
                        rest,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                    )
                } else {
                    let wrapped_ret = |val: VirExpr, post_env: &HashMap<String, VirExpr>| {
                        let mut e2 = post_env.clone();
                        for v in &modified {
                            e2.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))));
                        }
                        on_return(val, &e2)
                    };
                    let wrapped_fall = |val: VirExpr, post_env: &HashMap<String, VirExpr>| {
                        let mut e2 = post_env.clone();
                        for v in &modified {
                            e2.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))));
                        }
                        on_fallthrough(val, &e2)
                    };
                    self.lower_stmts_cps(
                        rest,
                        env,
                        var_types,
                        default_val,
                        &wrapped_ret,
                        &wrapped_fall,
                    )
                }
            }
            StmtKind::Proof(_) | StmtKind::Break { .. } | StmtKind::Next { .. } => {
                self.lower_stmts_cps(
                    rest,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                )
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_stmt_expr_nonlast(
        &self,
        e: &Expr,
        rest: &[Stmt],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        match &e.kind {
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let any_ret = if_cond_can_return(cond)
                    || stmts_can_return(then_branch)
                    || elsifs
                        .iter()
                        .any(|(c, b)| if_cond_can_return(c) || stmts_can_return(b))
                    || else_branch
                        .as_deref()
                        .map(stmts_can_return)
                        .unwrap_or(false);

                if !any_ret {
                    // Merge modified variables across branches with Ite so `rest` is lowered ONCE!
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_if(cond, then_branch, elsifs, else_branch.as_deref(), &mut modified);
                    if modified.is_empty() {
                        return self.lower_stmts_cps(
                            rest,
                            env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                        );
                    }
                    let merged = self.merge_if_envs(
                        cond,
                        then_branch,
                        elsifs,
                        else_branch.as_deref(),
                        env,
                        var_types,
                        &modified,
                    );
                    return self.bind_merged_vars(
                        &modified,
                        &merged,
                        env,
                        &|next_env| {
                            self.lower_stmts_cps(
                                rest,
                                next_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                            )
                        },
                    );
                }

                // Some branch may return: use CPS so returning branches exit directly while
                // falling-through branches proceed to `rest`.
                self.lower_if_cps(
                    cond,
                    then_branch,
                    elsifs,
                    else_branch.as_deref(),
                    env,
                    var_types,
                    default_val,
                    on_return,
                    &|_, after_env| {
                        self.lower_stmts_cps(
                            rest,
                            after_env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                        )
                    },
                )
            }
            ExprKind::Match { scrutinee, arms } => {
                let any_ret = expr_can_return(scrutinee)
                    || arms.iter().any(|arm| stmts_can_return(&arm.body));
                if !any_ret {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr(scrutinee, &mut modified);
                    for arm in arms {
                        collect_modified_vars_in_stmts(&arm.body, &mut modified);
                    }
                    if modified.is_empty() {
                        return self.lower_stmts_cps(
                            rest,
                            env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                        );
                    }
                }
                self.lower_match_cps(
                    scrutinee,
                    arms,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    &|_, after_env| {
                        self.lower_stmts_cps(
                            rest,
                            after_env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                        )
                    },
                )
            }
            ExprKind::OrControl { .. } => self.lower_value_then(
                e,
                env,
                var_types,
                default_val,
                on_return,
                &|_, after_env| {
                    self.lower_stmts_cps(
                        rest,
                        after_env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                    )
                },
            ),
            _ => {
                let mut next_env = env.clone();
                self.havoc_mut_calls_in_expr(e, &mut next_env);
                let cont = self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                );
                if expr_can_return(e) {
                    VirExpr::ite(
                        self.opaque_bool("expr_ret"),
                        on_return(VirExpr::Opaque(self.fresh_tmp("expr_ret_val")), &next_env),
                        cont,
                    )
                } else {
                    cont
                }
            }
        }
    }

    fn bind_merged_vars(
        &self,
        vars: &HashSet<String>,
        merged: &HashMap<String, VirExpr>,
        base_env: &HashMap<String, VirExpr>,
        cont: &EnvCont<'_>,
    ) -> VirExpr {
        let mut names: Vec<String> = vars.iter().cloned().collect();
        names.sort();
        self.bind_merged_vars_rec(&names, merged, base_env, cont)
    }

    fn bind_merged_vars_rec(
        &self,
        names: &[String],
        merged: &HashMap<String, VirExpr>,
        env: &HashMap<String, VirExpr>,
        cont: &EnvCont<'_>,
    ) -> VirExpr {
        let Some((first, rest)) = names.split_first() else {
            return cont(env);
        };
        if let Some(val) = merged.get(first) {
            self.bind_ssa(first, val.clone(), env, |next_env| {
                self.bind_merged_vars_rec(rest, merged, next_env, cont)
            })
        } else {
            self.bind_merged_vars_rec(rest, merged, env, cont)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn merge_if_envs(
        &self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        modified: &HashSet<String>,
    ) -> HashMap<String, VirExpr> {
        let (c_v, then_init_env) = self.lower_if_cond_env(cond, env, var_types);
        let then_env = self.eval_nonreturning_block_env(then_branch, &then_init_env, var_types);
        let else_env = if let Some(((next_cond, next_then), rest)) = elsifs.split_first() {
            self.merge_if_envs(
                next_cond,
                next_then,
                rest,
                else_branch,
                env,
                var_types,
                modified,
            )
        } else if let Some(eb) = else_branch {
            self.eval_nonreturning_block_env(eb, env, var_types)
        } else {
            env.clone()
        };

        let mut out = env.clone();
        for name in modified {
            if !env.contains_key(name)
                && !(then_env.contains_key(name) && else_env.contains_key(name))
            {
                continue;
            }
            let tv = then_env
                .get(name)
                .cloned()
                .unwrap_or_else(|| VirExpr::Var(name.clone()));
            let ev = else_env
                .get(name)
                .cloned()
                .unwrap_or_else(|| VirExpr::Var(name.clone()));
            if tv == ev {
                out.insert(name.clone(), tv);
            } else {
                out.insert(name.clone(), VirExpr::ite(c_v.clone(), tv, ev));
            }
        }
        out
    }

    fn eval_nonreturning_block_env(
        &self,
        stmts: &[Stmt],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> HashMap<String, VirExpr> {
        let mut cur_env = env.clone();
        let mut cur_types = var_types.clone();
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::TypedLet { name, ty, value } => {
                    let v = self.lower_expr_internal(value, None, &cur_env, &cur_types);
                    self.havoc_mut_calls_in_expr(value, &mut cur_env);
                    if let Some(t) = self
                        .resolve_type_expr_to_ty(ty)
                        .or_else(|| self.infer_expr_ty(value, &cur_types))
                    {
                        cur_types.insert(name.clone(), t);
                    }
                    cur_env.insert(name.clone(), v);
                }
                StmtKind::Assign { target, op, value } => {
                    let rhs = self.lower_expr_internal(value, None, &cur_env, &cur_types);
                    self.havoc_mut_calls_in_expr(value, &mut cur_env);
                    self.apply_assign_to_env(target, *op, value, rhs, &mut cur_env, &mut cur_types);
                }
                StmtKind::Expr(Expr {
                    kind:
                        ExprKind::If {
                            cond,
                            then_branch,
                            elsifs,
                            else_branch,
                        },
                    ..
                }) => {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_if(
                        cond,
                        then_branch,
                        elsifs,
                        else_branch.as_deref(),
                        &mut modified,
                    );
                    if !modified.is_empty() {
                        cur_env = self.merge_if_envs(
                            cond,
                            then_branch,
                            elsifs,
                            else_branch.as_deref(),
                            &cur_env,
                            &cur_types,
                            &modified,
                        );
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr(cond, &mut modified);
                    collect_modified_vars_in_stmts(body, &mut modified);
                    for v in modified {
                        cur_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))));
                    }
                }
                StmtKind::For { iter, body, .. } => {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr(iter, &mut modified);
                    collect_modified_vars_in_stmts(body, &mut modified);
                    for v in modified {
                        cur_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))));
                    }
                }
                StmtKind::Expr(e) => {
                    self.havoc_mut_calls_in_expr(e, &mut cur_env);
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr(e, &mut modified);
                    for v in modified {
                        cur_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("mut_{v}"))));
                    }
                }
                _ => {}
            }
        }
        cur_env
    }

    fn lower_if_cond_env(
        &self,
        cond: &IfCond,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> (VirExpr, HashMap<String, VirExpr>) {
        match cond {
            IfCond::Expr(e) => {
                let c_v = self.lower_expr_internal(e, None, env, var_types);
                let mut then_env = env.clone();
                self.havoc_mut_calls_in_expr(e, &mut then_env);
                (c_v, then_env)
            }
            IfCond::Binding { pattern, value } => {
                let mut then_env = env.clone();
                self.havoc_mut_calls_in_expr(value, &mut then_env);
                let mut bound = Vec::new();
                collect_pattern_idents(pattern, &mut bound);
                for name in bound {
                    then_env.insert(name.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("bind_{name}"))));
                }
                (self.opaque_bool("if_bind"), then_env)
            }
        }
    }

    fn lower_value_then(
        &self,
        expr: &Expr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        on_val: &CpsCont<'_>,
    ) -> VirExpr {
        match &expr.kind {
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => self.lower_if_cps(
                cond,
                then_branch,
                elsifs,
                else_branch.as_deref(),
                env,
                var_types,
                default_val,
                on_return,
                on_val,
            ),
            ExprKind::Match { scrutinee, arms } => self.lower_match_cps(
                scrutinee,
                arms,
                env,
                var_types,
                default_val,
                on_return,
                on_val,
            ),
            ExprKind::OrControl {
                expr: inner,
                fallback,
            } => {
                let (ok_cond, ok_val) = self.lower_or_control_probe(inner, env, var_types);
                let mut after_env = env.clone();
                self.havoc_mut_calls_in_expr(inner, &mut after_env);
                let then_v = on_val(ok_val, &after_env);
                let else_v = match fallback {
                    OrFallback::Return(opt_e) => match opt_e {
                        Some(re) => self.lower_value_then(
                            re,
                            &after_env,
                            var_types,
                            default_val,
                            on_return,
                            &|v, e2| on_return(v, e2),
                        ),
                        None => on_return(default_val.clone(), &after_env),
                    },
                    OrFallback::Expr(fe) => self.lower_value_then(
                        fe,
                        &after_env,
                        var_types,
                        default_val,
                        on_return,
                        on_val,
                    ),
                    OrFallback::Block(stmts) => self.lower_stmts_cps(
                        stmts,
                        &after_env,
                        var_types,
                        default_val,
                        on_return,
                        on_val,
                    ),
                    OrFallback::Break | OrFallback::Next => {
                        on_val(VirExpr::Opaque(self.fresh_tmp("or_ctrl")), &after_env)
                    }
                };
                VirExpr::ite(ok_cond, then_v, else_v)
            }
            _ => {
                let v = self.lower_expr_internal(expr, None, env, var_types);
                let mut next_env = env.clone();
                self.havoc_mut_calls_in_expr(expr, &mut next_env);
                let normal = on_val(v, &next_env);
                if expr_can_return(expr) {
                    VirExpr::ite(
                        self.opaque_bool("sub_ret"),
                        on_return(VirExpr::Opaque(self.fresh_tmp("sub_ret_val")), &next_env),
                        normal,
                    )
                } else {
                    normal
                }
            }
        }
    }

    fn lower_or_control_probe(
        &self,
        inner: &Expr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> (VirExpr, VirExpr) {
        // Model `a.checked_add(b)` / `a.checked_sub(b)` on unsigned integers accurately!
        if let ExprKind::Call { callee, args, .. } = &inner.kind {
            if args.len() == 1 {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if let Some(bty) = self.infer_expr_ty(base, var_types) {
                        let a = self.lower_expr_internal(base, None, env, var_types);
                        let b = self.lower_expr_internal(&args[0].value, None, env, var_types);
                        if field == "checked_add" {
                            if let Some((lo, hi)) = int_min_max_for_ty(bty.base_ty()) {
                                let sum = VirExpr::add(a, b);
                                let ok = VirExpr::and(
                                    VirExpr::le(VirExpr::Int(lo), sum.clone()),
                                    VirExpr::le(sum.clone(), VirExpr::Int(hi)),
                                );
                                return (ok, sum);
                            }
                        } else if field == "checked_sub" {
                            if let Some((lo, hi)) = int_min_max_for_ty(bty.base_ty()) {
                                let diff = VirExpr::sub(a, b);
                                let ok = VirExpr::and(
                                    VirExpr::le(VirExpr::Int(lo), diff.clone()),
                                    VirExpr::le(diff.clone(), VirExpr::Int(hi)),
                                );
                                return (ok, diff);
                            }
                        }
                    }
                }
            }
        }
        (
            self.opaque_bool("or_ok"),
            VirExpr::Opaque(self.fresh_tmp("or_val")),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_assign_cps(
        &self,
        target: &AssignTarget,
        op: AssignOp,
        value_ast: &Expr,
        rhs: VirExpr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        rest: &[Stmt],
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        match target {
            AssignTarget::Expr(Expr {
                kind: ExprKind::Ident(name),
                ..
            }) => {
                let cur = env
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| VirExpr::Var(name.clone()));
                let new_val = self.apply_assign_op(op, cur, rhs);
                self.bind_ssa(name, new_val, env, |next_env| {
                    self.lower_stmts_cps(
                        rest,
                        next_env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                    )
                })
            }
            AssignTarget::Expr(Expr {
                kind: ExprKind::FieldRef(field),
                ..
            }) => {
                let cur = env
                    .get("self")
                    .cloned()
                    .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                let cur_field = VirExpr::Field {
                    base: Box::new(cur.clone()),
                    field: field.clone(),
                };
                let new_field = self.apply_assign_op(op, cur_field, rhs);
                let updated = VirExpr::StructUpdate {
                    base: Box::new(cur),
                    updates: vec![(field.clone(), new_field)],
                };
                let mut next_env = env.clone();
                next_env.insert("self".to_string(), updated);
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                )
            }
            AssignTarget::Expr(lhs @ Expr {
                kind: ExprKind::FieldAccess { .. },
                ..
            }) => {
                let mut next_env = env.clone();
                if let Some((root_name, path)) = extract_field_path(lhs) {
                    let cur_root = next_env
                        .get(&root_name)
                        .cloned()
                        .unwrap_or_else(|| VirExpr::Var(root_name.clone()));
                    let updated = self.update_nested_field(&cur_root, &path, op, rhs);
                    next_env.insert(root_name, updated);
                } else if let Some(root_name) = extract_root_ident(lhs) {
                    next_env.insert(
                        root_name.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("field_mut_{root_name}"))),
                    );
                }
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                )
            }
            AssignTarget::Expr(lhs @ Expr {
                kind: ExprKind::Index { .. },
                ..
            }) => {
                let mut next_env = env.clone();
                if let Some(root_name) = extract_root_ident(lhs) {
                    next_env.insert(
                        root_name.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("idx_mut_{root_name}"))),
                    );
                }
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                )
            }
            AssignTarget::StructFields(fields) => {
                if is_cheap_vir(&rhs) || fields.len() <= 1 {
                    let mut next_env = env.clone();
                    for (field_name, local_name) in fields {
                        next_env.insert(
                            local_name.clone(),
                            VirExpr::Field {
                                base: Box::new(rhs.clone()),
                                field: field_name.clone(),
                            },
                        );
                    }
                    self.lower_stmts_cps(
                        rest,
                        &next_env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                    )
                } else {
                    let tmp = self.fresh_tmp("scrut");
                    let mut next_env = env.clone();
                    for (field_name, local_name) in fields {
                        next_env.insert(
                            local_name.clone(),
                            VirExpr::Field {
                                base: Box::new(VirExpr::Var(tmp.clone())),
                                field: field_name.clone(),
                            },
                        );
                    }
                    let body = self.lower_stmts_cps(
                        rest,
                        &next_env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                    );
                    VirExpr::Let {
                        name: tmp,
                        val: Box::new(rhs),
                        body: Box::new(body),
                    }
                }
            }
            AssignTarget::Tuple(names) => {
                let mut next_env = env.clone();
                if let ExprKind::Tuple(elems) = &value_ast.kind {
                    if elems.len() == names.len() && op == AssignOp::Assign {
                        let vals: Vec<VirExpr> = elems
                            .iter()
                            .map(|el| self.lower_expr_internal(el, None, env, var_types))
                            .collect();
                        return self.bind_many_ssa(names, &vals, env, &|bound_env| {
                            self.lower_stmts_cps(
                                rest,
                                bound_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                            )
                        });
                    }
                }
                for name in names {
                    next_env.insert(
                        name.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("tup_{name}"))),
                    );
                }
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                )
            }
            AssignTarget::Multi(targets) => {
                let mut next_env = env.clone();
                if let ExprKind::Tuple(elems) = &value_ast.kind {
                    if elems.len() == targets.len() && op == AssignOp::Assign {
                        let vals: Vec<VirExpr> = elems
                            .iter()
                            .map(|el| self.lower_expr_internal(el, None, env, var_types))
                            .collect();
                        let mut dummy_types = var_types.clone();
                        for (t, v) in targets.iter().zip(vals.into_iter()) {
                            self.apply_assign_to_env(
                                &AssignTarget::Expr(t.clone()),
                                AssignOp::Assign,
                                value_ast,
                                v,
                                &mut next_env,
                                &mut dummy_types,
                            );
                        }
                        return self.lower_stmts_cps(
                            rest,
                            &next_env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                        );
                    }
                }
                for t in targets {
                    if let Some(root) = extract_root_ident(t) {
                        next_env.insert(
                            root.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("multi_{root}"))),
                        );
                    }
                }
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                )
            }
            AssignTarget::Expr(other) => {
                let mut next_env = env.clone();
                if let Some(root) = extract_root_ident(other) {
                    next_env.insert(
                        root.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("assign_{root}"))),
                    );
                }
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                )
            }
        }
    }

    fn bind_many_ssa(
        &self,
        names: &[String],
        vals: &[VirExpr],
        env: &HashMap<String, VirExpr>,
        cont: &EnvCont<'_>,
    ) -> VirExpr {
        if names.is_empty() {
            return cont(env);
        }
        self.bind_ssa(&names[0], vals[0].clone(), env, |next_env| {
            self.bind_many_ssa(&names[1..], &vals[1..], next_env, cont)
        })
    }

    fn apply_assign_to_env(
        &self,
        target: &AssignTarget,
        op: AssignOp,
        value_ast: &Expr,
        rhs: VirExpr,
        env: &mut HashMap<String, VirExpr>,
        var_types: &mut HashMap<String, Ty>,
    ) {
        match target {
            AssignTarget::Expr(Expr {
                kind: ExprKind::Ident(name),
                ..
            }) => {
                if !var_types.contains_key(name) {
                    if let Some(t) = self.infer_expr_ty(value_ast, var_types) {
                        var_types.insert(name.clone(), t);
                    }
                }
                let cur = env
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| VirExpr::Var(name.clone()));
                let new_val = self.apply_assign_op(op, cur, rhs);
                env.insert(name.clone(), new_val);
            }
            AssignTarget::Expr(Expr {
                kind: ExprKind::FieldRef(field),
                ..
            }) => {
                let cur = env
                    .get("self")
                    .cloned()
                    .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                let cur_field = VirExpr::Field {
                    base: Box::new(cur.clone()),
                    field: field.clone(),
                };
                let new_field = self.apply_assign_op(op, cur_field, rhs);
                env.insert(
                    "self".to_string(),
                    VirExpr::StructUpdate {
                        base: Box::new(cur),
                        updates: vec![(field.clone(), new_field)],
                    },
                );
            }
            AssignTarget::Expr(lhs @ Expr {
                kind: ExprKind::FieldAccess { .. },
                ..
            }) => {
                if let Some((root_name, path)) = extract_field_path(lhs) {
                    let cur_root = env
                        .get(&root_name)
                        .cloned()
                        .unwrap_or_else(|| VirExpr::Var(root_name.clone()));
                    let updated = self.update_nested_field(&cur_root, &path, op, rhs);
                    env.insert(root_name, updated);
                } else if let Some(root_name) = extract_root_ident(lhs) {
                    env.insert(
                        root_name.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("field_mut_{root_name}"))),
                    );
                }
            }
            AssignTarget::StructFields(fields) => {
                for (field_name, local_name) in fields {
                    env.insert(
                        local_name.clone(),
                        VirExpr::Field {
                            base: Box::new(rhs.clone()),
                            field: field_name.clone(),
                        },
                    );
                }
            }
            AssignTarget::Tuple(names) => {
                if let ExprKind::Tuple(elems) = &value_ast.kind {
                    if elems.len() == names.len() && op == AssignOp::Assign {
                        let vals: Vec<VirExpr> = elems
                            .iter()
                            .map(|el| self.lower_expr_internal(el, None, env, var_types))
                            .collect();
                        for (n, v) in names.iter().zip(vals.into_iter()) {
                            env.insert(n.clone(), v);
                        }
                        return;
                    }
                }
                for name in names {
                    env.insert(
                        name.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("tup_{name}"))),
                    );
                }
            }
            AssignTarget::Multi(targets) => {
                if let ExprKind::Tuple(elems) = &value_ast.kind {
                    if elems.len() == targets.len() && op == AssignOp::Assign {
                        let vals: Vec<VirExpr> = elems
                            .iter()
                            .map(|el| self.lower_expr_internal(el, None, env, var_types))
                            .collect();
                        for (t, v) in targets.iter().zip(vals.into_iter()) {
                            self.apply_assign_to_env(
                                &AssignTarget::Expr(t.clone()),
                                AssignOp::Assign,
                                value_ast,
                                v,
                                env,
                                var_types,
                            );
                        }
                        return;
                    }
                }
                for t in targets {
                    if let Some(root) = extract_root_ident(t) {
                        env.insert(
                            root.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("multi_{root}"))),
                        );
                    }
                }
            }
            AssignTarget::Expr(other) => {
                if let Some(root) = extract_root_ident(other) {
                    env.insert(
                        root.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("assign_{root}"))),
                    );
                }
            }
        }
    }

    fn update_nested_field(
        &self,
        cur: &VirExpr,
        path: &[String],
        op: AssignOp,
        rhs: VirExpr,
    ) -> VirExpr {
        debug_assert!(!path.is_empty());
        let field = &path[0];
        let cur_field = VirExpr::Field {
            base: Box::new(cur.clone()),
            field: field.clone(),
        };
        let new_field = if path.len() == 1 {
            self.apply_assign_op(op, cur_field, rhs)
        } else {
            self.update_nested_field(&cur_field, &path[1..], op, rhs)
        };
        VirExpr::StructUpdate {
            base: Box::new(cur.clone()),
            updates: vec![(field.clone(), new_field)],
        }
    }

    fn apply_assign_op(&self, op: AssignOp, cur: VirExpr, rhs: VirExpr) -> VirExpr {
        match op {
            AssignOp::Assign => rhs,
            AssignOp::CoalesceAssign => VirExpr::ite(self.opaque_bool("coalesce"), rhs, cur),
            AssignOp::AddAssign => VirExpr::add(cur, rhs),
            AssignOp::SubAssign => VirExpr::sub(cur, rhs),
            AssignOp::MulAssign => VirExpr::mul(cur, rhs),
            AssignOp::DivAssign => VirExpr::tdiv(cur, rhs),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_if_cps(
        &self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        let (c_v, then_env) = self.lower_if_cond_env(cond, env, var_types);
        let mut else_init_env = env.clone();
        match cond {
            IfCond::Expr(e) => self.havoc_mut_calls_in_expr(e, &mut else_init_env),
            IfCond::Binding { value, .. } => self.havoc_mut_calls_in_expr(value, &mut else_init_env),
        }
        let t_v = self.lower_stmts_cps(
            then_branch,
            &then_env,
            var_types,
            default_val,
            on_return,
            on_fallthrough,
        );
        let e_v = if let Some(((next_cond, next_then), rest)) = elsifs.split_first() {
            self.lower_if_cps(
                next_cond,
                next_then,
                rest,
                else_branch,
                &else_init_env,
                var_types,
                default_val,
                on_return,
                on_fallthrough,
            )
        } else if let Some(eb) = else_branch {
            self.lower_stmts_cps(
                eb,
                &else_init_env,
                var_types,
                default_val,
                on_return,
                on_fallthrough,
            )
        } else {
            on_fallthrough(VirExpr::Unit, &else_init_env)
        };
        VirExpr::ite(c_v, t_v, e_v)
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_match_cps(
        &self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        if arms.is_empty() {
            return on_fallthrough(VirExpr::Unit, env);
        }
        let scrut_v = self.lower_expr_internal(scrutinee, None, env, var_types);
        let mut after_env = env.clone();
        self.havoc_mut_calls_in_expr(scrutinee, &mut after_env);
        if matches!(scrut_v, VirExpr::Var(_)) {
            self.lower_match_arms_cps(
                &scrut_v,
                arms,
                &after_env,
                var_types,
                default_val,
                false,
                false,
                on_return,
                on_fallthrough,
            )
        } else {
            let tmp = self.fresh_tmp("scrut");
            let body = self.lower_match_arms_cps(
                &VirExpr::Var(tmp.clone()),
                arms,
                &after_env,
                var_types,
                default_val,
                false,
                false,
                on_return,
                on_fallthrough,
            );
            VirExpr::Let {
                name: tmp,
                val: Box::new(scrut_v),
                body: Box::new(body),
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_match_arms_cps(
        &self,
        scrut: &VirExpr,
        arms: &[MatchArm],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        seen_bool_true: bool,
        seen_bool_false: bool,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        let Some((first, rest)) = arms.split_first() else {
            return on_fallthrough(VirExpr::Opaque(self.fresh_tmp("unmatched")), env);
        };
        match &first.pattern {
            Pattern::Wildcard => self.lower_stmts_cps(
                &first.body,
                env,
                var_types,
                default_val,
                on_return,
                on_fallthrough,
            ),
            Pattern::Ident(name) => self.bind_ssa(name, scrut.clone(), env, |arm_env| {
                self.lower_stmts_cps(
                    &first.body,
                    arm_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                )
            }),
            Pattern::Literal(lit_expr) => {
                let is_true = matches!(lit_expr.kind, ExprKind::BoolLit(true));
                let is_false = matches!(lit_expr.kind, ExprKind::BoolLit(false));
                if (is_true && seen_bool_false) || (is_false && seen_bool_true) {
                    return self.lower_stmts_cps(
                        &first.body,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                    );
                }
                let lit_v = self.lower_expr_internal(lit_expr, None, env, var_types);
                let cond = VirExpr::eq(scrut.clone(), lit_v);
                let then_v = self.lower_stmts_cps(
                    &first.body,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                );
                let else_v = self.lower_match_arms_cps(
                    scrut,
                    rest,
                    env,
                    var_types,
                    default_val,
                    seen_bool_true || is_true,
                    seen_bool_false || is_false,
                    on_return,
                    on_fallthrough,
                );
                VirExpr::ite(cond, then_v, else_v)
            }
            pat => {
                let mut arm_env = env.clone();
                let mut bound = Vec::new();
                collect_pattern_idents(pat, &mut bound);
                for b in bound {
                    arm_env.insert(b.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("pat_{b}"))));
                }
                let then_v = self.lower_stmts_cps(
                    &first.body,
                    &arm_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                );
                if let Some(cond) = self.pattern_match_cond(scrut, pat, None, env, var_types) {
                    let else_v = self.lower_match_arms_cps(
                        scrut,
                        rest,
                        env,
                        var_types,
                        default_val,
                        seen_bool_true,
                        seen_bool_false,
                        on_return,
                        on_fallthrough,
                    );
                    VirExpr::ite(cond, then_v, else_v)
                } else if pattern_is_irrefutable(pat) {
                    then_v
                } else {
                    // Refutable but unsupported pattern (e.g. enum variant / tuple literal):
                    // soundly model as opaque branch instead of unconditionally dropping rest!
                    let else_v = self.lower_match_arms_cps(
                        scrut,
                        rest,
                        env,
                        var_types,
                        default_val,
                        seen_bool_true,
                        seen_bool_false,
                        on_return,
                        on_fallthrough,
                    );
                    VirExpr::ite(self.opaque_bool("pat_match"), then_v, else_v)
                }
            }
        }
    }

    fn havoc_mut_calls_in_expr(&self, expr: &Expr, env: &mut HashMap<String, VirExpr>) {
        match &expr.kind {
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                self.havoc_mut_calls_in_expr(callee, env);
                let callee_name = self.resolve_verified_callee_name_only(callee);
                let param_info = callee_name
                    .as_deref()
                    .and_then(|n| self.fn_param_info.get(n));
                for (i, a) in args.iter().enumerate() {
                    self.havoc_mut_calls_in_expr(&a.value, env);
                    let is_explicit_mut = matches!(
                        a.value.kind,
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            ..
                        }
                    );
                    let is_param_mut = param_info
                        .and_then(|pi| {
                            if let Some(aname) = &a.name {
                                pi.iter().find(|(pn, _, _)| pn == aname)
                            } else {
                                pi.get(i)
                            }
                        })
                        .map(|(_, mode, _)| *mode == ParamMode::Mut)
                        .unwrap_or(false);
                    if is_explicit_mut || is_param_mut {
                        let inner = match &a.value.kind {
                            ExprKind::Unary {
                                op: UnaryOp::Mut,
                                expr: e,
                            } => e.as_ref(),
                            _ => &a.value,
                        };
                        if let Some(root) = extract_root_ident(inner) {
                            env.insert(
                                root.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("mutcall_{root}"))),
                            );
                        }
                    }
                }
                // Mutating method call (`obj.foo!(...)`) may mutate `obj`
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field.ends_with('!') {
                        if let Some(root) = extract_root_ident(base) {
                            env.insert(
                                root.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("mutmethod_{root}"))),
                            );
                        }
                    }
                }
                if let Some(b) = block {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_stmts(&b.body, &mut modified);
                    for v in modified {
                        env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("blk_{v}"))),
                        );
                    }
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.havoc_mut_calls_in_expr(left, env);
                self.havoc_mut_calls_in_expr(right, env);
            }
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                self.havoc_mut_calls_in_expr(inner, env);
            }
            ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                self.havoc_mut_calls_in_expr(base, env);
            }
            ExprKind::Index { base, index } => {
                self.havoc_mut_calls_in_expr(base, env);
                self.havoc_mut_calls_in_expr(index, env);
            }
            ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
                for e in elems {
                    self.havoc_mut_calls_in_expr(e, env);
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                self.havoc_mut_calls_in_expr(base, env);
                for (_, v) in updates {
                    self.havoc_mut_calls_in_expr(v, env);
                }
            }
            ExprKind::MapLit(entries) => {
                for (k, v) in entries {
                    self.havoc_mut_calls_in_expr(k, env);
                    self.havoc_mut_calls_in_expr(v, env);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.havoc_mut_calls_in_expr(e, env);
                    }
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.havoc_mut_calls_in_expr(s, env);
                }
                if let Some(e) = end {
                    self.havoc_mut_calls_in_expr(e, env);
                }
            }
            ExprKind::OrControl { expr, fallback } => {
                self.havoc_mut_calls_in_expr(expr, env);
                match fallback {
                    OrFallback::Expr(e) | OrFallback::Return(Some(e)) => {
                        self.havoc_mut_calls_in_expr(e, env);
                    }
                    OrFallback::Block(stmts) => {
                        let mut modified = HashSet::new();
                        collect_modified_vars_in_stmts(stmts, &mut modified);
                        for v in modified {
                            env.insert(
                                v.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("or_{v}"))),
                            );
                        }
                    }
                    _ => {}
                }
            }
            ExprKind::TrustedBlock { body, .. } => {
                let mut modified = HashSet::new();
                collect_modified_vars_in_stmts(body, &mut modified);
                for v in modified {
                    env.insert(
                        v.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("trusted_{v}"))),
                    );
                }
            }
            _ => {}
        }
    }

    fn resolve_call_args(
        &self,
        callee_name: &str,
        receiver: Option<VirExpr>,
        args: &[Arg],
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> Option<Vec<VirExpr>> {
        let param_info = self.fn_param_info.get(callee_name)?;
        let mut slots: Vec<Option<VirExpr>> = vec![None; param_info.len()];
        let mut pos = 0usize;
        if let Some(recv) = receiver {
            if slots.is_empty() {
                return None;
            }
            slots[0] = Some(recv);
            pos = 1;
        }
        for arg in args {
            let lowered = self.lower_expr_internal(&arg.value, self_replacement, env, var_types);
            if let Some(aname) = &arg.name {
                let idx = param_info.iter().position(|(pn, _, _)| pn == aname)?;
                if slots[idx].is_some() {
                    return None;
                }
                slots[idx] = Some(lowered);
            } else {
                while pos < slots.len() && slots[pos].is_some() {
                    pos += 1;
                }
                if pos >= slots.len() {
                    return None;
                }
                slots[pos] = Some(lowered);
                pos += 1;
            }
        }
        let mut out = Vec::with_capacity(param_info.len());
        for (i, slot) in slots.into_iter().enumerate() {
            if let Some(v) = slot {
                out.push(v);
            } else if let Some(def_expr) = &param_info[i].2 {
                out.push(self.lower_expr_internal(def_expr, None, &HashMap::new(), &HashMap::new()));
            } else {
                return None;
            }
        }
        Some(out)
    }

    fn collect_body_checks(
        &self,
        expr: &Expr,
        guards: &mut Vec<VirExpr>,
        env: &mut HashMap<String, VirExpr>,
        var_types: &mut HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) {
        match &expr.kind {
            ExprKind::Ident(name) => {
                // Zero-arg implicit `self` call to a verified `impl`/`extend` method
                if !env.contains_key(name) && !var_types.contains_key(name) {
                    if let Some(owner) = var_types.get("self").and_then(ty_owner_name) {
                        let qualified = format!("{owner}.{name}");
                        if self.fn_summaries.contains_key(&qualified) {
                            let self_vir = env
                                .get("self")
                                .cloned()
                                .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                            out.callees_seen.push((qualified.clone(), expr.span));
                            if let Some(lowered_args) = self.resolve_call_args(
                                &qualified,
                                Some(self_vir),
                                &[],
                                None,
                                env,
                                var_types,
                            ) {
                                out.calls.push(CallCheck {
                                    callee: qualified,
                                    args: lowered_args,
                                    guards: guards.clone(),
                                    span: expr.span,
                                });
                            }
                        }
                    }
                }
            }
            ExprKind::Binary { op, left, right } => {
                self.collect_body_checks(left, guards, env, var_types, out);
                match op {
                    BinOp::And | BinOp::Implies => {
                        let saved = guards.len();
                        let g = self.lower_expr_internal(left, None, env, var_types);
                        guards.push(g);
                        self.collect_body_checks(right, guards, env, var_types, out);
                        guards.truncate(saved);
                    }
                    BinOp::Or => {
                        let saved = guards.len();
                        let g = self.lower_expr_internal(left, None, env, var_types);
                        guards.push(VirExpr::not(g));
                        self.collect_body_checks(right, guards, env, var_types, out);
                        guards.truncate(saved);
                    }
                    BinOp::Div | BinOp::Rem => {
                        self.collect_body_checks(right, guards, env, var_types, out);
                        let l = self.lower_expr_internal(left, None, env, var_types);
                        let r = self.lower_expr_internal(right, None, env, var_types);
                        let lhs_ty = self
                            .infer_expr_ty(left, var_types)
                            .or_else(|| self.infer_expr_ty(right, var_types));
                        let signed_min = match lhs_ty {
                            Some(t) => Self::signed_min_for_ty(&t),
                            None => Some(i64_min()),
                        };
                        out.divs.push(DivCheck {
                            lhs: l,
                            rhs: r,
                            signed_min,
                            guards: guards.clone(),
                            span: expr.span,
                        });
                    }
                    _ => {
                        self.collect_body_checks(right, guards, env, var_types, out);
                    }
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let _ = self.collect_if_checks(
                    cond,
                    then_branch,
                    elsifs,
                    else_branch.as_deref(),
                    guards,
                    env,
                    var_types,
                    out,
                );
            }
            ExprKind::Match { scrutinee, arms } => {
                let _ = self.collect_match_checks(scrutinee, arms, guards, env, var_types, out);
            }
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                self.collect_body_checks(inner, guards, env, var_types, out);
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                // Visit subexpressions of callee without double-triggering zero-arg method checks
                match &callee.kind {
                    ExprKind::Ident(_) => {}
                    ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                        self.collect_body_checks(base, guards, env, var_types, out);
                    }
                    _ => {
                        self.collect_body_checks(callee, guards, env, var_types, out);
                    }
                }
                for a in args {
                    self.collect_body_checks(&a.value, guards, env, var_types, out);
                }
                // Check `.trunc_div(rhs)` safety
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "trunc_div" && args.len() == 1 {
                        let l = self.lower_expr_internal(base, None, env, var_types);
                        let r = self.lower_expr_internal(&args[0].value, None, env, var_types);
                        let lhs_ty = self.infer_expr_ty(base, var_types);
                        let signed_min = match lhs_ty {
                            Some(t) => Self::signed_min_for_ty(&t),
                            None => Some(i64_min()),
                        };
                        out.divs.push(DivCheck {
                            lhs: l,
                            rhs: r,
                            signed_min,
                            guards: guards.clone(),
                            span: expr.span,
                        });
                    }
                }
                // Check call-site `requires` & recursion/`decreases` for verified/contracted callees
                if let Some((callee_name, receiver)) =
                    self.resolve_verified_callee(callee, None, env, var_types)
                {
                    out.callees_seen.push((callee_name.clone(), expr.span));
                    if let Some(lowered_args) = self.resolve_call_args(
                        &callee_name,
                        receiver,
                        args,
                        None,
                        env,
                        var_types,
                    ) {
                        out.calls.push(CallCheck {
                            callee: callee_name,
                            args: lowered_args,
                            guards: guards.clone(),
                            span: expr.span,
                        });
                    }
                }
                // Check block body if present (havocing block params)
                if let Some(b) = block {
                    let mut blk_env = env.clone();
                    for bp in &b.params {
                        blk_env.insert(
                            bp.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("bparam_{bp}"))),
                        );
                    }
                    let mut blk_types = var_types.clone();
                    let _ = self.collect_body_checks_block(
                        &b.body,
                        guards,
                        &mut blk_env,
                        &mut blk_types,
                        out,
                    );
                }
                // Havoc any variables mutated by this call
                self.havoc_mut_calls_in_expr(expr, env);
            }
            ExprKind::FieldAccess { base, field, .. } => {
                self.collect_body_checks(base, guards, env, var_types, out);
                if field == "to_u64_exact" {
                    let b_vir = self.lower_expr_internal(base, None, env, var_types);
                    out.casts.push(CastCheck {
                        expr: b_vir,
                        min: BigInt::zero(),
                        max: u64_max(),
                        guards: guards.clone(),
                        span: expr.span,
                    });
                } else if field == "to_i64_exact" {
                    let b_vir = self.lower_expr_internal(base, None, env, var_types);
                    out.casts.push(CastCheck {
                        expr: b_vir,
                        min: i64_min(),
                        max: i64_max(),
                        guards: guards.clone(),
                        span: expr.span,
                    });
                } else if let Some((callee_name, Some(recv_vir))) =
                    self.resolve_verified_callee(expr, None, env, var_types)
                {
                    // Zero-arg verified method call `obj.method` (no parentheses)
                    out.callees_seen.push((callee_name.clone(), expr.span));
                    if let Some(lowered_args) = self.resolve_call_args(
                        &callee_name,
                        Some(recv_vir),
                        &[],
                        None,
                        env,
                        var_types,
                    ) {
                        out.calls.push(CallCheck {
                            callee: callee_name,
                            args: lowered_args,
                            guards: guards.clone(),
                            span: expr.span,
                        });
                    }
                }
            }
            ExprKind::Path { base, .. } => {
                self.collect_body_checks(base, guards, env, var_types, out);
            }
            ExprKind::Index { base, index } => {
                self.collect_body_checks(base, guards, env, var_types, out);
                self.collect_body_checks(index, guards, env, var_types, out);
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.collect_body_checks(s, guards, env, var_types, out);
                }
                if let Some(e) = end {
                    self.collect_body_checks(e, guards, env, var_types, out);
                }
            }
            ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
                for e in elems {
                    self.collect_body_checks(e, guards, env, var_types, out);
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                self.collect_body_checks(base, guards, env, var_types, out);
                for (_, v) in updates {
                    self.collect_body_checks(v, guards, env, var_types, out);
                }
            }
            ExprKind::MapLit(entries) => {
                for (k, v) in entries {
                    self.collect_body_checks(k, guards, env, var_types, out);
                    self.collect_body_checks(v, guards, env, var_types, out);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.collect_body_checks(e, guards, env, var_types, out);
                    }
                }
            }
            ExprKind::OrControl {
                expr: inner,
                fallback,
            } => {
                self.collect_body_checks(inner, guards, env, var_types, out);
                let (ok_cond, _) = self.lower_or_control_probe(inner, env, var_types);
                let mut fb_env = env.clone();
                let mut fb_types = var_types.clone();
                let fb_saved = guards.len();
                guards.push(VirExpr::not(ok_cond.clone()));
                match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                        self.collect_body_checks(e, guards, &mut fb_env, &mut fb_types, out);
                    }
                    OrFallback::Block(stmts) => {
                        let _ = self.collect_body_checks_block(
                            stmts,
                            guards,
                            &mut fb_env,
                            &mut fb_types,
                            out,
                        );
                    }
                    OrFallback::Return(None) | OrFallback::Break | OrFallback::Next => {}
                }
                guards.truncate(fb_saved);
                // If fallback always returns (e.g. `or return err`), `ok_cond` holds afterwards!
                if matches!(fallback, OrFallback::Return(_)) {
                    guards.push(ok_cond);
                } else {
                    // Merge any mutations from fallback
                    let mut modified = HashSet::new();
                    match fallback {
                        OrFallback::Expr(e) => collect_modified_vars_in_expr(e, &mut modified),
                        OrFallback::Block(stmts) => {
                            collect_modified_vars_in_stmts(stmts, &mut modified)
                        }
                        _ => {}
                    }
                    for v in modified {
                        env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("or_mut_{v}"))),
                        );
                    }
                }
            }
            ExprKind::Forall {
                var, domain, body, ..
            } => {
                self.collect_body_checks(domain, guards, env, var_types, out);
                let mut q_env = env.clone();
                q_env.insert(
                    var.clone(),
                    VirExpr::Opaque(self.fresh_tmp(&format!("forall_{var}"))),
                );
                let mut q_types = var_types.clone();
                self.collect_body_checks(body, guards, &mut q_env, &mut q_types, out);
            }
            ExprKind::Lambda { params, body } => {
                // Lambda may be invoked in arbitrary contexts; check without outer path guards
                let mut l_env = env.clone();
                for p in params {
                    l_env.insert(
                        p.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("lam_{p}"))),
                    );
                }
                let mut l_types = var_types.clone();
                let mut empty_guards = Vec::new();
                self.collect_body_checks(body, &mut empty_guards, &mut l_env, &mut l_types, out);
            }
            ExprKind::TrustedBlock { body, .. } => {
                // Trusted block is explicitly TCB (audited), but havoc any variables it modifies
                let mut modified = HashSet::new();
                collect_modified_vars_in_stmts(body, &mut modified);
                for v in modified {
                    env.insert(
                        v.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("trusted_{v}"))),
                    );
                }
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_if_checks(
        &self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
        guards: &mut Vec<VirExpr>,
        env: &mut HashMap<String, VirExpr>,
        var_types: &mut HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) -> bool {
        let saved_len = guards.len();
        let mut surviving: Vec<(Option<VirExpr>, HashMap<String, VirExpr>)> = Vec::new();
        let mut neg_guards_for_after: Vec<VirExpr> = Vec::new();

        // Main `if` branch
        let (first_cond_vir, mut then_env) = match cond {
            IfCond::Expr(ce) => {
                self.collect_body_checks(ce, guards, env, var_types, out);
                let g = self.lower_expr_internal(ce, None, env, var_types);
                (Some(g), env.clone())
            }
            IfCond::Binding { pattern, value } => {
                self.collect_body_checks(value, guards, env, var_types, out);
                let mut te = env.clone();
                let mut bound = Vec::new();
                collect_pattern_idents(pattern, &mut bound);
                for b in bound {
                    te.insert(b.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("bind_{b}"))));
                }
                (None, te)
            }
        };

        let mut then_types = var_types.clone();
        let then_saved = guards.len();
        if let Some(ref g) = first_cond_vir {
            guards.push(g.clone());
        }
        let then_ret = self.collect_body_checks_block(
            then_branch,
            guards,
            &mut then_env,
            &mut then_types,
            out,
        );
        guards.truncate(then_saved);
        if let Some(g) = first_cond_vir {
            if then_ret {
                neg_guards_for_after.push(VirExpr::not(g.clone()));
            } else {
                surviving.push((Some(g.clone()), then_env));
            }
            guards.push(VirExpr::not(g));
        } else if !then_ret {
            surviving.push((None, then_env));
        }

        // `elsif` branches
        for (ec, eb) in elsifs {
            let (ec_vir, mut eb_env) = match ec {
                IfCond::Expr(ce) => {
                    self.collect_body_checks(ce, guards, env, var_types, out);
                    let g = self.lower_expr_internal(ce, None, env, var_types);
                    (Some(g), env.clone())
                }
                IfCond::Binding { pattern, value } => {
                    self.collect_body_checks(value, guards, env, var_types, out);
                    let mut ee = env.clone();
                    let mut bound = Vec::new();
                    collect_pattern_idents(pattern, &mut bound);
                    for b in bound {
                        ee.insert(b.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("bind_{b}"))));
                    }
                    (None, ee)
                }
            };
            let mut eb_types = var_types.clone();
            let eb_saved = guards.len();
            if let Some(ref g) = ec_vir {
                guards.push(g.clone());
            }
            let eb_ret =
                self.collect_body_checks_block(eb, guards, &mut eb_env, &mut eb_types, out);
            guards.truncate(eb_saved);
            if let Some(g) = ec_vir {
                if eb_ret {
                    neg_guards_for_after.push(VirExpr::not(g.clone()));
                } else {
                    surviving.push((Some(g.clone()), eb_env));
                }
                guards.push(VirExpr::not(g));
            } else if !eb_ret {
                surviving.push((None, eb_env));
            }
        }

        // `else` branch (or implicit fallthrough if absent)
        let else_ret = if let Some(eb) = else_branch {
            let mut eb_env = env.clone();
            let mut eb_types = var_types.clone();
            let r = self.collect_body_checks_block(eb, guards, &mut eb_env, &mut eb_types, out);
            if !r {
                surviving.push((None, eb_env));
            }
            r
        } else {
            surviving.push((None, env.clone()));
            false
        };

        guards.truncate(saved_len);

        // If every branch returned, code after this `if` is unreachable!
        if surviving.is_empty() && else_ret {
            return true;
        }

        // Propagate negation of unconditionally returning branches to subsequent statements!
        // (Only when no surviving earlier branch had an opaque binding condition.)
        if surviving.len() == 1 && neg_guards_for_after.len() == (1 + elsifs.len()) {
            guards.extend(neg_guards_for_after);
        } else if !neg_guards_for_after.is_empty() && elsifs.is_empty() && else_branch.is_none() {
            guards.extend(neg_guards_for_after);
        } else if else_ret && elsifs.is_empty() && surviving.len() == 1 {
            // `if c { ... } else { return ... }` => `c` holds after!
            if let Some((Some(c), _)) = surviving.first() {
                guards.push(c.clone());
            }
        }

        // Merge surviving branch environments back into `env`!
        self.merge_surviving_envs(env, &surviving);
        false
    }

    fn collect_match_checks(
        &self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        guards: &mut Vec<VirExpr>,
        env: &mut HashMap<String, VirExpr>,
        var_types: &mut HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) -> bool {
        self.collect_body_checks(scrutinee, guards, env, var_types, out);
        let scrut_vir = self.lower_expr_internal(scrutinee, None, env, var_types);
        let saved_len = guards.len();
        let mut surviving: Vec<(Option<VirExpr>, HashMap<String, VirExpr>)> = Vec::new();
        let mut hit_irrefutable = false;

        for arm in arms {
            match &arm.pattern {
                Pattern::Wildcard => {
                    let mut arm_env = env.clone();
                    let mut arm_types = var_types.clone();
                    let ret = self.collect_body_checks_block(
                        &arm.body,
                        guards,
                        &mut arm_env,
                        &mut arm_types,
                        out,
                    );
                    if !ret {
                        surviving.push((None, arm_env));
                    }
                    hit_irrefutable = true;
                    break;
                }
                Pattern::Ident(name) => {
                    let mut arm_env = env.clone();
                    arm_env.insert(name.clone(), scrut_vir.clone());
                    let mut arm_types = var_types.clone();
                    if let Some(st) = self.infer_expr_ty(scrutinee, var_types) {
                        arm_types.insert(name.clone(), st);
                    }
                    let ret = self.collect_body_checks_block(
                        &arm.body,
                        guards,
                        &mut arm_env,
                        &mut arm_types,
                        out,
                    );
                    if !ret {
                        // Restore/remove pattern-local binding if it wasn't in outer env
                        if !env.contains_key(name) {
                            arm_env.remove(name);
                        }
                        surviving.push((None, arm_env));
                    }
                    hit_irrefutable = true;
                    break;
                }
                pat => {
                    self.collect_pattern_checks(pat, guards, env, var_types, out);
                    let mut arm_env = env.clone();
                    let mut bound = Vec::new();
                    collect_pattern_idents(pat, &mut bound);
                    for b in &bound {
                        arm_env.insert(
                            b.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("pat_{b}"))),
                        );
                    }
                    let mut arm_types = var_types.clone();
                    if let Some(cond) =
                        self.pattern_match_cond(&scrut_vir, pat, None, env, var_types)
                    {
                        let arm_saved = guards.len();
                        guards.push(cond.clone());
                        let ret = self.collect_body_checks_block(
                            &arm.body,
                            guards,
                            &mut arm_env,
                            &mut arm_types,
                            out,
                        );
                        guards.truncate(arm_saved);
                        if !ret {
                            for b in &bound {
                                if !env.contains_key(b) {
                                    arm_env.remove(b);
                                }
                            }
                            surviving.push((Some(cond.clone()), arm_env));
                        }
                        guards.push(VirExpr::not(cond));
                    } else {
                        let ret = self.collect_body_checks_block(
                            &arm.body,
                            guards,
                            &mut arm_env,
                            &mut arm_types,
                            out,
                        );
                        if !ret {
                            for b in &bound {
                                if !env.contains_key(b) {
                                    arm_env.remove(b);
                                }
                            }
                            surviving.push((None, arm_env));
                        }
                        if pattern_is_irrefutable(pat) {
                            hit_irrefutable = true;
                            break;
                        }
                    }
                }
            }
        }
        guards.truncate(saved_len);

        if hit_irrefutable && surviving.is_empty() {
            return true;
        }
        if !hit_irrefutable {
            surviving.push((None, env.clone()));
        }
        self.merge_surviving_envs(env, &surviving);
        false
    }

    fn merge_surviving_envs(
        &self,
        env: &mut HashMap<String, VirExpr>,
        surviving: &[(Option<VirExpr>, HashMap<String, VirExpr>)],
    ) {
        if surviving.is_empty() {
            return;
        }
        if surviving.len() == 1 {
            *env = surviving[0].1.clone();
            return;
        }
        // Collect all keys that appear in `env` or any surviving branch
        let mut keys: HashSet<String> = env.keys().cloned().collect();
        for (_, branch_env) in surviving {
            for k in branch_env.keys() {
                keys.insert(k.clone());
            }
        }
        let mut sorted_keys: Vec<String> = keys.into_iter().collect();
        sorted_keys.sort();

        for k in sorted_keys {
            let vals: Vec<VirExpr> = surviving
                .iter()
                .map(|(_, be)| {
                    be.get(&k)
                        .cloned()
                        .unwrap_or_else(|| VirExpr::Var(k.clone()))
                })
                .collect();
            if vals.iter().all(|v| *v == vals[0]) {
                env.insert(k, vals.into_iter().next().unwrap());
            } else {
                // Build nested Ite chain from right to left; if any non-last branch has no
                // exact condition, use an opaque bool so the solver explores both values!
                let mut acc = vals.last().unwrap().clone();
                for i in (0..surviving.len() - 1).rev() {
                    let cond = surviving[i]
                        .0
                        .clone()
                        .unwrap_or_else(|| self.opaque_bool(&format!("merge_{k}")));
                    acc = VirExpr::ite(cond, vals[i].clone(), acc);
                }
                env.insert(k, acc);
            }
        }
    }

    fn resolve_verified_callee_name_only(&self, callee: &Expr) -> Option<String> {
        match &callee.kind {
            ExprKind::Ident(name) if name != "old" && self.fn_summaries.contains_key(name) => {
                Some(name.clone())
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if let ExprKind::Ident(m) = &base.kind {
                    if self.known_modules.contains(m) && self.fn_summaries.contains_key(field) {
                        return Some(field.clone());
                    }
                }
                None
            }
            ExprKind::Path { base, member } => {
                if let ExprKind::Ident(m) = &base.kind {
                    if self.known_modules.contains(m) && self.fn_summaries.contains_key(member) {
                        return Some(member.clone());
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn resolve_verified_callee(
        &self,
        callee: &Expr,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> Option<(String, Option<VirExpr>)> {
        match &callee.kind {
            ExprKind::Ident(name) if name != "old" => {
                // Inside an `impl`/`extend` method, check implicit `self` verified method first
                if let Some(owner) = var_types.get("self").and_then(ty_owner_name) {
                    let qualified = format!("{owner}.{name}");
                    if self.fn_summaries.contains_key(&qualified) {
                        let self_vir = self_replacement
                            .cloned()
                            .or_else(|| env.get("self").cloned())
                            .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                        return Some((qualified, Some(self_vir)));
                    }
                }
                if self.fn_summaries.contains_key(name) {
                    return Some((name.clone(), None));
                }
                None
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if let ExprKind::Ident(m) = &base.kind {
                    if self.known_modules.contains(m) && self.fn_summaries.contains_key(field) {
                        return Some((field.clone(), None));
                    }
                }
                // Check receiver type for verified `impl`/`extend` methods (`obj.method(...)`)
                if let Some(owner) = self.infer_expr_ty(base, var_types).and_then(|t| ty_owner_name(&t)) {
                    let qualified = format!("{owner}.{field}");
                    if self.fn_summaries.contains_key(&qualified) {
                        let recv_vir =
                            self.lower_expr_internal(base, self_replacement, env, var_types);
                        return Some((qualified, Some(recv_vir)));
                    }
                }
                None
            }
            ExprKind::Path { base, member } => {
                if let ExprKind::Ident(m) = &base.kind {
                    if self.known_modules.contains(m) && self.fn_summaries.contains_key(member) {
                        return Some((member.clone(), None));
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn collect_pattern_checks(
        &self,
        pat: &Pattern,
        guards: &mut Vec<VirExpr>,
        env: &mut HashMap<String, VirExpr>,
        var_types: &mut HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) {
        match pat {
            Pattern::Literal(e) => {
                self.collect_body_checks(e, guards, env, var_types, out);
            }
            Pattern::Range { start, end, .. } => {
                self.collect_body_checks(start, guards, env, var_types, out);
                self.collect_body_checks(end, guards, env, var_types, out);
            }
            Pattern::Or(pats) | Pattern::Tuple(pats) => {
                for p in pats {
                    self.collect_pattern_checks(p, guards, env, var_types, out);
                }
            }
            Pattern::Variant { args, .. } => {
                for p in args {
                    self.collect_pattern_checks(p, guards, env, var_types, out);
                }
            }
            _ => {}
        }
    }

    /// Returns `true` if this block unconditionally returns (control never falls through).
    fn collect_body_checks_block(
        &self,
        stmts: &[Stmt],
        guards: &mut Vec<VirExpr>,
        local_env: &mut HashMap<String, VirExpr>,
        local_types: &mut HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) -> bool {
        let saved_len = guards.len();
        let mut always_returns = false;
        for (idx, stmt) in stmts.iter().enumerate() {
            match &stmt.kind {
                StmtKind::Expr(Expr {
                    kind:
                        ExprKind::If {
                            cond,
                            then_branch,
                            elsifs,
                            else_branch,
                        },
                    ..
                }) => {
                    if self.collect_if_checks(
                        cond,
                        then_branch,
                        elsifs,
                        else_branch.as_deref(),
                        guards,
                        local_env,
                        local_types,
                        out,
                    ) {
                        always_returns = true;
                        break;
                    }
                }
                StmtKind::Expr(Expr {
                    kind: ExprKind::Match { scrutinee, arms },
                    ..
                }) => {
                    if self.collect_match_checks(
                        scrutinee,
                        arms,
                        guards,
                        local_env,
                        local_types,
                        out,
                    ) {
                        always_returns = true;
                        break;
                    }
                }
                StmtKind::Expr(e) => {
                    self.collect_body_checks(e, guards, local_env, local_types, out);
                }
                StmtKind::TypedLet { name, ty, value } => {
                    let pre_env = local_env.clone();
                    let pre_types = local_types.clone();
                    self.collect_body_checks(value, guards, local_env, local_types, out);
                    let v = match &value.kind {
                        ExprKind::OrControl {
                            expr: inner,
                            fallback: OrFallback::Return(_),
                        } => self.lower_or_control_probe(inner, &pre_env, &pre_types).1,
                        _ => self.lower_expr_internal(value, None, &pre_env, &pre_types),
                    };
                    if let Some(t) = self
                        .resolve_type_expr_to_ty(ty)
                        .or_else(|| self.infer_expr_ty(value, &pre_types))
                    {
                        local_types.insert(name.clone(), t);
                    }
                    local_env.insert(name.clone(), v);
                }
                StmtKind::Assign { target, op, value } => {
                    // Check target subexpressions (e.g. index or base in `arr[a/b] = v`)
                    match target {
                        AssignTarget::Expr(lhs) => {
                            if !matches!(lhs.kind, ExprKind::Ident(_) | ExprKind::FieldRef(_)) {
                                self.collect_body_checks(lhs, guards, local_env, local_types, out);
                            }
                        }
                        AssignTarget::Multi(targets) => {
                            for lhs in targets {
                                if !matches!(lhs.kind, ExprKind::Ident(_) | ExprKind::FieldRef(_)) {
                                    self.collect_body_checks(
                                        lhs,
                                        guards,
                                        local_env,
                                        local_types,
                                        out,
                                    );
                                }
                            }
                        }
                        AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                    }
                    let pre_env = local_env.clone();
                    let pre_types = local_types.clone();
                    self.collect_body_checks(value, guards, local_env, local_types, out);
                    let rhs = match &value.kind {
                        ExprKind::OrControl {
                            expr: inner,
                            fallback: OrFallback::Return(_),
                        } => self.lower_or_control_probe(inner, &pre_env, &pre_types).1,
                        _ => self.lower_expr_internal(value, None, &pre_env, &pre_types),
                    };
                    if matches!(op, AssignOp::DivAssign) {
                        if let AssignTarget::Expr(lhs) = target {
                            let cur = self.lower_expr_internal(lhs, None, local_env, local_types);
                            let lhs_ty = self.infer_expr_ty(lhs, local_types);
                            let signed_min = match lhs_ty {
                                Some(t) => Self::signed_min_for_ty(&t),
                                None => Some(i64_min()),
                            };
                            out.divs.push(DivCheck {
                                lhs: cur,
                                rhs: rhs.clone(),
                                signed_min,
                                guards: guards.clone(),
                                span: stmt.span,
                            });
                        }
                    }
                    self.apply_assign_to_env(target, *op, value, rhs, local_env, local_types);
                }
                StmtKind::Return { value, guard } => match guard {
                    None => {
                        if let Some(e) = value {
                            self.collect_body_checks(e, guards, local_env, local_types, out);
                        }
                        always_returns = true;
                        break;
                    }
                    Some(PostfixGuard::If(cond)) => {
                        self.collect_body_checks(cond, guards, local_env, local_types, out);
                        let g = self.lower_expr_internal(cond, None, local_env, local_types);
                        if let Some(e) = value {
                            let mut ret_env = local_env.clone();
                            let mut ret_types = local_types.clone();
                            let ret_saved = guards.len();
                            guards.push(g.clone());
                            self.collect_body_checks(e, guards, &mut ret_env, &mut ret_types, out);
                            guards.truncate(ret_saved);
                        }
                        guards.push(VirExpr::not(g));
                    }
                    Some(PostfixGuard::Unless(cond)) => {
                        self.collect_body_checks(cond, guards, local_env, local_types, out);
                        let g = self.lower_expr_internal(cond, None, local_env, local_types);
                        if let Some(e) = value {
                            let mut ret_env = local_env.clone();
                            let mut ret_types = local_types.clone();
                            let ret_saved = guards.len();
                            guards.push(VirExpr::not(g.clone()));
                            self.collect_body_checks(e, guards, &mut ret_env, &mut ret_types, out);
                            guards.truncate(ret_saved);
                        }
                        guards.push(g);
                    }
                },
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        self.collect_body_checks(c, guards, local_env, local_types, out);
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    // Any variable modified inside the loop may have arbitrary value on entry to
                    // any iteration and after exit!
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr(cond, &mut modified);
                    collect_modified_vars_in_stmts(body, &mut modified);

                    let mut loop_env = local_env.clone();
                    for v in &modified {
                        loop_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("while_{v}"))),
                        );
                    }
                    let mut loop_types = local_types.clone();
                    let while_saved = guards.len();
                    self.collect_body_checks(cond, guards, &mut loop_env, &mut loop_types, out);
                    let cond_vir = self.lower_expr_internal(cond, None, &loop_env, &loop_types);
                    guards.push(cond_vir);
                    let _ = self.collect_body_checks_block(
                        body,
                        guards,
                        &mut loop_env,
                        &mut loop_types,
                        out,
                    );
                    guards.truncate(while_saved);

                    // Havoc all modified vars in post-loop env with fresh opaques
                    for v in &modified {
                        local_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("post_while_{v}"))),
                        );
                    }
                }
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                } => {
                    self.collect_body_checks(iter, guards, local_env, local_types, out);

                    // Lower range bounds BEFORE havocing loop variables
                    let range_bounds = match (&pattern, &iter.kind) {
                        (
                            Pattern::Ident(var_name),
                            ExprKind::Range {
                                start,
                                end,
                                inclusive,
                            },
                        ) => {
                            let s = start
                                .as_deref()
                                .map(|e| self.lower_expr_internal(e, None, local_env, local_types));
                            let e = end
                                .as_deref()
                                .map(|e| self.lower_expr_internal(e, None, local_env, local_types));
                            Some((var_name.clone(), s, e, *inclusive))
                        }
                        _ => None,
                    };

                    let mut modified = HashSet::new();
                    collect_modified_vars_in_stmts(body, &mut modified);
                    let mut pat_vars = Vec::new();
                    collect_pattern_idents(pattern, &mut pat_vars);

                    let mut loop_env = local_env.clone();
                    for v in &modified {
                        loop_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("for_{v}"))),
                        );
                    }
                    for pv in &pat_vars {
                        loop_env.insert(
                            pv.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("forvar_{pv}"))),
                        );
                    }

                    let for_saved = guards.len();
                    if let Some((vname, s, e, inclusive)) = range_bounds {
                        if let Some(vexpr) = loop_env.get(&vname).cloned() {
                            if let Some(sv) = s {
                                guards.push(VirExpr::le(sv, vexpr.clone()));
                            }
                            if let Some(ev) = e {
                                let hi = if inclusive {
                                    VirExpr::le(vexpr, ev)
                                } else {
                                    VirExpr::lt(vexpr, ev)
                                };
                                guards.push(hi);
                            }
                        }
                    }

                    let mut loop_types = local_types.clone();
                    let _ = self.collect_body_checks_block(
                        body,
                        guards,
                        &mut loop_env,
                        &mut loop_types,
                        out,
                    );
                    guards.truncate(for_saved);

                    // Havoc all variables modified inside the loop body for subsequent statements
                    for v in &modified {
                        local_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("post_for_{v}"))),
                        );
                    }
                }
                StmtKind::Defer(body) => {
                    // Defer executes at scope exit, after subsequent statements may have modified vars
                    let mut later_modified = HashSet::new();
                    collect_modified_vars_in_stmts(&stmts[idx + 1..], &mut later_modified);
                    let mut defer_env = local_env.clone();
                    for v in &later_modified {
                        defer_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("defer_in_{v}"))),
                        );
                    }
                    let mut defer_types = local_types.clone();
                    let _ = self.collect_body_checks_block(
                        body,
                        guards,
                        &mut defer_env,
                        &mut defer_types,
                        out,
                    );
                }
                StmtKind::Proof(body) => {
                    let mut p_env = local_env.clone();
                    let mut p_types = local_types.clone();
                    let _ = self.collect_body_checks_block(
                        body,
                        guards,
                        &mut p_env,
                        &mut p_types,
                        out,
                    );
                }
            }
        }
        guards.truncate(saved_len);
        always_returns
    }

    fn lower_expr_internal(
        &self,
        expr: &Expr,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> VirExpr {
        self.lower_expr_with_consts(expr, self_replacement, env, var_types, &mut HashSet::new())
    }

    fn lower_expr_with_consts(
        &self,
        expr: &Expr,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        active_consts: &mut HashSet<String>,
    ) -> VirExpr {
        match &expr.kind {
            ExprKind::IntLit(raw) => VirExpr::Int(parse_int_lit(raw)),
            ExprKind::BoolLit(b) => VirExpr::Bool(*b),
            ExprKind::Ident(name) => {
                if name == "self" {
                    if let Some(rep) = self_replacement {
                        return rep.clone();
                    }
                }
                if let Some(mapped) = env.get(name) {
                    mapped.clone()
                } else if !var_types.contains_key(name) {
                    // Implicit zero-arg method call on `self` inside `impl`/`extend`
                    if let Some(Ty::Struct { name: st_name, .. }) =
                        var_types.get("self").map(|t| t.base_ty())
                    {
                        if self
                            .checked
                            .methods
                            .contains_key(&(st_name.clone(), name.clone()))
                        {
                            let self_val = self_replacement
                                .cloned()
                                .or_else(|| env.get("self").cloned())
                                .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                            return VirExpr::FnCall {
                                name: format!("{st_name}.{name}"),
                                args: vec![self_val],
                            };
                        }
                    }
                    if let Some((_, const_expr)) = self.consts.get(name) {
                        if active_consts.insert(name.clone()) {
                            let v = self.lower_expr_with_consts(
                                const_expr,
                                None,
                                &HashMap::new(),
                                &HashMap::new(),
                                active_consts,
                            );
                            active_consts.remove(name);
                            v
                        } else {
                            VirExpr::Var(name.clone())
                        }
                    } else {
                        VirExpr::Var(name.clone())
                    }
                } else {
                    VirExpr::Var(name.clone())
                }
            }
            ExprKind::FieldRef(field) => {
                let base = if let Some(rep) = self_replacement {
                    rep.clone()
                } else if let Some(mapped) = env.get("self") {
                    mapped.clone()
                } else {
                    VirExpr::Var("self".to_string())
                };
                VirExpr::Field {
                    base: Box::new(base),
                    field: field.clone(),
                }
            }
            ExprKind::Path { base, member } => {
                if let ExprKind::Ident(b) = &base.kind {
                    match (b.as_str(), member.as_str()) {
                        ("Int64" | "Int" | "ISize", "MIN") => return VirExpr::Int(i64_min()),
                        ("Int64" | "Int" | "ISize", "MAX") => return VirExpr::Int(i64_max()),
                        ("UInt64" | "UInt" | "Size" | "USize", "MAX") => {
                            return VirExpr::Int(u64_max());
                        }
                        ("UInt64" | "UInt" | "Size" | "USize", "MIN") => return VirExpr::int(0),
                        ("Int32", "MIN") => return VirExpr::int(i32::MIN as i64),
                        ("Int32", "MAX") => return VirExpr::int(i32::MAX as i64),
                        ("UInt32", "MAX") => return VirExpr::Int(BigInt::from_u64(u32::MAX as u64)),
                        ("UInt32", "MIN") => return VirExpr::int(0),
                        ("Int16", "MIN") => return VirExpr::int(i16::MIN as i64),
                        ("Int16", "MAX") => return VirExpr::int(i16::MAX as i64),
                        ("UInt16", "MAX") => return VirExpr::int(u16::MAX as i64),
                        ("UInt16", "MIN") => return VirExpr::int(0),
                        ("Int8", "MIN") => return VirExpr::int(-128),
                        ("Int8", "MAX") => return VirExpr::int(127),
                        ("UInt8", "MAX") => return VirExpr::int(255),
                        ("UInt8", "MIN") => return VirExpr::int(0),
                        _ => {}
                    }
                }
                VirExpr::Field {
                    base: Box::new(self.lower_expr_with_consts(
                        base,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    )),
                    field: member.clone(),
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if field == "to_int" || field == "to_i128" || field == "to_u64_exact" || field == "to_i64_exact" {
                    return self.lower_expr_with_consts(
                        base,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    );
                }
                if field == "to_u128" {
                    // Soundly treat `.to_u128` as exact identity only when receiver is known unsigned
                    if self
                        .infer_expr_ty(base, var_types)
                        .map(|t| Self::is_unsigned_ty(&t))
                        .unwrap_or(false)
                    {
                        return self.lower_expr_with_consts(
                            base,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        );
                    }
                }
                if let Some((callee_name, Some(recv_vir))) =
                    self.resolve_verified_callee(expr, self_replacement, env, var_types)
                {
                    if self
                        .fn_summaries
                        .get(&callee_name)
                        .map(|s| s.has_mut_params)
                        .unwrap_or(false)
                    {
                        return VirExpr::Opaque(self.fresh_tmp("mut_call"));
                    }
                    if let Some(resolved_args) = self.resolve_call_args(
                        &callee_name,
                        Some(recv_vir),
                        &[],
                        self_replacement,
                        env,
                        var_types,
                    ) {
                        return VirExpr::FnCall {
                            name: callee_name,
                            args: resolved_args,
                        };
                    }
                }
                VirExpr::Field {
                    base: Box::new(self.lower_expr_with_consts(
                        base,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    )),
                    field: field.clone(),
                }
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::Ident(name) = &callee.kind {
                    if name == "old" && args.len() == 1 {
                        return self.lower_expr_with_consts(
                            &args[0].value,
                            self_replacement,
                            &HashMap::new(),
                            var_types,
                            active_consts,
                        );
                    }
                }
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "trunc_div" && args.len() == 1 {
                        let l = self.lower_expr_with_consts(
                            base,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        );
                        let r = self.lower_expr_with_consts(
                            &args[0].value,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        );
                        return VirExpr::tdiv(l, r);
                    }
                }
                if let Some((callee_name, receiver)) =
                    self.resolve_verified_callee(callee, self_replacement, env, var_types)
                {
                    if self
                        .fn_summaries
                        .get(&callee_name)
                        .map(|s| s.has_mut_params)
                        .unwrap_or(false)
                    {
                        return VirExpr::Opaque(self.fresh_tmp("mut_call"));
                    }
                    if let Some(resolved_args) = self.resolve_call_args(
                        &callee_name,
                        receiver,
                        args,
                        self_replacement,
                        env,
                        var_types,
                    ) {
                        return VirExpr::FnCall {
                            name: callee_name,
                            args: resolved_args,
                        };
                    }
                }
                if let ExprKind::Ident(name) = &callee.kind {
                    if !name.ends_with('!') && args.iter().all(|a| a.name.is_none()) {
                        // Check if this is an implicit `self` method call inside `impl`/`extend`
                        if let Some(st_name) = var_types.get("self").and_then(ty_owner_name) {
                            if !self.checked.functions.contains_key(name)
                                && self
                                    .checked
                                    .methods
                                    .contains_key(&(st_name.clone(), name.clone()))
                            {
                                let self_val = self_replacement
                                    .cloned()
                                    .or_else(|| env.get("self").cloned())
                                    .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                                let mut lowered_args = vec![self_val];
                                for a in args {
                                    lowered_args.push(self.lower_expr_with_consts(
                                        &a.value,
                                        self_replacement,
                                        env,
                                        var_types,
                                        active_consts,
                                    ));
                                }
                                return VirExpr::FnCall {
                                    name: format!("{st_name}.{name}"),
                                    args: lowered_args,
                                };
                            }
                        }
                        let lowered_args = args
                            .iter()
                            .map(|a| {
                                self.lower_expr_with_consts(
                                    &a.value,
                                    self_replacement,
                                    env,
                                    var_types,
                                    active_consts,
                                )
                            })
                            .collect();
                        return VirExpr::FnCall {
                            name: name.clone(),
                            args: lowered_args,
                        };
                    }
                }
                VirExpr::Opaque(self.fresh_tmp("call"))
            }
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Not => VirExpr::not(self.lower_expr_with_consts(
                    inner,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                )),
                UnaryOp::Neg => VirExpr::Neg(Box::new(self.lower_expr_with_consts(
                    inner,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                ))),
                UnaryOp::Take | UnaryOp::Mut => self.lower_expr_with_consts(
                    inner,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                ),
                UnaryOp::Try => VirExpr::Opaque(self.fresh_tmp("try")),
            },
            ExprKind::Binary { op, left, right } => {
                if matches!(op, BinOp::In) {
                    return self.lower_in_expr(left, right, self_replacement, env, var_types);
                }
                let l = self.lower_expr_with_consts(
                    left,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                let r = self.lower_expr_with_consts(
                    right,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                match op {
                    BinOp::Implies => VirExpr::implies(l, r),
                    BinOp::And => VirExpr::and(l, r),
                    BinOp::Or => VirExpr::or(l, r),
                    BinOp::Eq => VirExpr::eq(l, r),
                    BinOp::Ne => VirExpr::ne(l, r),
                    BinOp::Lt => VirExpr::lt(l, r),
                    BinOp::Le => VirExpr::le(l, r),
                    BinOp::Gt => VirExpr::gt(l, r),
                    BinOp::Ge => VirExpr::ge(l, r),
                    BinOp::Add => VirExpr::add(l, r),
                    BinOp::Sub => VirExpr::sub(l, r),
                    BinOp::Mul => VirExpr::mul(l, r),
                    BinOp::Div => VirExpr::tdiv(l, r),
                    BinOp::Rem => VirExpr::tmod(l, r),
                    BinOp::BitAnd => VirExpr::BitAnd(Box::new(l), Box::new(r)),
                    BinOp::BitOr => VirExpr::BitOr(Box::new(l), Box::new(r)),
                    BinOp::BitXor => VirExpr::BitXor(Box::new(l), Box::new(r)),
                    BinOp::Shl => VirExpr::Shl(Box::new(l), Box::new(r)),
                    BinOp::Shr => VirExpr::Shr(Box::new(l), Box::new(r)),
                    BinOp::Coalesce | BinOp::In => VirExpr::Opaque(self.fresh_tmp("binop")),
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let mut expr_env = env.clone();
                if let Some(rep) = self_replacement {
                    expr_env.insert("self".to_string(), rep.clone());
                }
                self.lower_if_cps(
                    cond,
                    then_branch,
                    elsifs,
                    else_branch.as_deref(),
                    &expr_env,
                    var_types,
                    &VirExpr::Unit,
                    &|v, _| v,
                    &|v, _| v,
                )
            }
            ExprKind::Match { scrutinee, arms } => {
                let mut expr_env = env.clone();
                if let Some(rep) = self_replacement {
                    expr_env.insert("self".to_string(), rep.clone());
                }
                self.lower_match_cps(
                    scrutinee,
                    arms,
                    &expr_env,
                    var_types,
                    &VirExpr::Unit,
                    &|v, _| v,
                    &|v, _| v,
                )
            }
            ExprKind::StructUpdate { base, updates } => {
                let b = self.lower_expr_with_consts(
                    base,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                if updates.is_empty() {
                    b
                } else {
                    let ups = updates
                        .iter()
                        .map(|(fname, fval)| {
                            (
                                fname.clone(),
                                self.lower_expr_with_consts(
                                    fval,
                                    self_replacement,
                                    env,
                                    var_types,
                                    active_consts,
                                ),
                            )
                        })
                        .collect();
                    VirExpr::StructUpdate {
                        base: Box::new(b),
                        updates: ups,
                    }
                }
            }
            _ => VirExpr::Opaque(self.fresh_tmp("expr")),
        }
    }

    fn lower_in_expr(
        &self,
        left: &Expr,
        right: &Expr,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> VirExpr {
        let l = self.lower_expr_internal(left, self_replacement, env, var_types);
        match &right.kind {
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => match (start.as_deref(), end.as_deref()) {
                (Some(s), Some(e)) => {
                    let sv = self.lower_expr_internal(s, self_replacement, env, var_types);
                    let ev = self.lower_expr_internal(e, self_replacement, env, var_types);
                    let hi = if *inclusive {
                        VirExpr::le(l.clone(), ev)
                    } else {
                        VirExpr::lt(l.clone(), ev)
                    };
                    VirExpr::and(VirExpr::le(sv, l), hi)
                }
                (Some(s), None) => VirExpr::le(
                    self.lower_expr_internal(s, self_replacement, env, var_types),
                    l,
                ),
                (None, Some(e)) => {
                    let ev = self.lower_expr_internal(e, self_replacement, env, var_types);
                    if *inclusive {
                        VirExpr::le(l, ev)
                    } else {
                        VirExpr::lt(l, ev)
                    }
                }
                (None, None) => VirExpr::Bool(true),
            },
            ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) => {
                if elems.is_empty() {
                    VirExpr::Bool(false)
                } else {
                    let mut iter = elems.iter().map(|el| {
                        VirExpr::eq(
                            l.clone(),
                            self.lower_expr_internal(el, self_replacement, env, var_types),
                        )
                    });
                    let first = iter.next().unwrap();
                    iter.fold(first, VirExpr::or)
                }
            }
            // Sound fallback: unknown container membership is opaque (NOT `false`!)
            _ => self.opaque_bool("in"),
        }
    }

    fn pattern_match_cond(
        &self,
        scrut: &VirExpr,
        pat: &Pattern,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> Option<VirExpr> {
        match pat {
            Pattern::Literal(lit_expr) => {
                let lit_v = self.lower_expr_internal(lit_expr, self_replacement, env, var_types);
                Some(VirExpr::eq(scrut.clone(), lit_v))
            }
            Pattern::Range {
                start,
                end,
                inclusive,
            } => {
                let sv = self.lower_expr_internal(start, self_replacement, env, var_types);
                let ev = self.lower_expr_internal(end, self_replacement, env, var_types);
                let hi = if *inclusive {
                    VirExpr::le(scrut.clone(), ev)
                } else {
                    VirExpr::lt(scrut.clone(), ev)
                };
                Some(VirExpr::and(VirExpr::le(sv, scrut.clone()), hi))
            }
            Pattern::Or(pats) => {
                let mut conds = Vec::with_capacity(pats.len());
                for p in pats {
                    match self.pattern_match_cond(scrut, p, self_replacement, env, var_types) {
                        Some(c) => conds.push(c),
                        None => return None,
                    }
                }
                if conds.is_empty() {
                    Some(VirExpr::Bool(false))
                } else {
                    let mut iter = conds.into_iter();
                    let first = iter.next().unwrap();
                    Some(iter.fold(first, VirExpr::or))
                }
            }
            Pattern::Wildcard | Pattern::Ident(_) => None,
            _ => None,
        }
    }
}

fn ty_owner_name(ty: &Ty) -> Option<String> {
    match ty.base_ty() {
        Ty::Struct { name, .. } => Some(name.clone()),
        Ty::Enum(name) => Some(name.clone()),
        Ty::Int64 => Some("Int64".to_string()),
        Ty::Int32 => Some("Int32".to_string()),
        Ty::Int16 => Some("Int16".to_string()),
        Ty::Int8 => Some("Int8".to_string()),
        Ty::UInt64 => Some("UInt64".to_string()),
        Ty::UInt32 => Some("UInt32".to_string()),
        Ty::UInt16 => Some("UInt16".to_string()),
        Ty::UInt8 => Some("UInt8".to_string()),
        Ty::Bool => Some("Bool".to_string()),
        _ => None,
    }
}

fn format_type_owner(ty: &TypeExpr) -> String {
    match &ty.kind {
        TypeKind::Named { path, .. } => path.join("::"),
        TypeKind::Mut(inner) => format_type_owner(inner),
        other => format!("{other:?}"),
    }
}

fn int_min_max_for_ty(ty: &Ty) -> Option<(BigInt, BigInt)> {
    match ty {
        Ty::UInt64 => Some((BigInt::zero(), u64_max())),
        Ty::Int64 => Some((i64_min(), i64_max())),
        Ty::UInt32 => Some((BigInt::zero(), BigInt::from_u64(u32::MAX as u64))),
        Ty::Int32 => Some((
            BigInt::from_i64(i32::MIN as i64),
            BigInt::from_i64(i32::MAX as i64),
        )),
        Ty::UInt16 => Some((BigInt::zero(), BigInt::from_i64(u16::MAX as i64))),
        Ty::Int16 => Some((
            BigInt::from_i64(i16::MIN as i64),
            BigInt::from_i64(i16::MAX as i64),
        )),
        Ty::UInt8 => Some((BigInt::zero(), BigInt::from_i64(255))),
        Ty::Int8 => Some((BigInt::from_i64(-128), BigInt::from_i64(127))),
        _ => None,
    }
}

fn is_cheap_vir(e: &VirExpr) -> bool {
    matches!(
        e,
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) | VirExpr::Opaque(_)
    )
}

fn is_struct_vir(e: &VirExpr) -> bool {
    match e {
        VirExpr::StructUpdate { .. } => true,
        VirExpr::Ite(_, t, el) => is_struct_vir(t) || is_struct_vir(el),
        VirExpr::Let { body, .. } => is_struct_vir(body),
        _ => false,
    }
}

fn pattern_is_irrefutable(pat: &Pattern) -> bool {
    match pat {
        Pattern::Wildcard | Pattern::Ident(_) => true,
        Pattern::Tuple(pats) => pats.iter().all(pattern_is_irrefutable),
        Pattern::Or(pats) => pats.iter().any(pattern_is_irrefutable),
        Pattern::Literal(_) | Pattern::Range { .. } | Pattern::Variant { .. } => false,
    }
}

fn collect_pattern_idents(pat: &Pattern, out: &mut Vec<String>) {
    match pat {
        Pattern::Ident(name) => out.push(name.clone()),
        Pattern::Tuple(pats) | Pattern::Or(pats) => {
            for p in pats {
                collect_pattern_idents(p, out);
            }
        }
        Pattern::Variant { args, .. } => {
            for p in args {
                collect_pattern_idents(p, out);
            }
        }
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
    }
}

fn extract_field_path(expr: &Expr) -> Option<(String, Vec<String>)> {
    let mut path = Vec::new();
    let mut cur = expr;
    loop {
        match &cur.kind {
            ExprKind::FieldAccess { base, field, .. } => {
                path.push(field.clone());
                cur = base;
            }
            ExprKind::Ident(name) => {
                if path.is_empty() {
                    return None;
                }
                path.reverse();
                return Some((name.clone(), path));
            }
            ExprKind::FieldRef(field) => {
                path.push(field.clone());
                path.reverse();
                return Some(("self".to_string(), path));
            }
            _ => return None,
        }
    }
}

fn extract_root_ident(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Ident(name) => Some(name.clone()),
        ExprKind::FieldRef(_) => Some("self".to_string()),
        ExprKind::FieldAccess { base, .. }
        | ExprKind::Index { base, .. }
        | ExprKind::Path { base, .. } => extract_root_ident(base),
        ExprKind::Unary { expr: inner, .. } => extract_root_ident(inner),
        _ => None,
    }
}

fn body_mutates_field_ref(body: Option<&FnBody>) -> bool {
    let Some(body) = body else {
        return false;
    };
    let mut modified = HashSet::new();
    match body {
        FnBody::Expr(e) => collect_modified_vars_in_expr(e, &mut modified),
        FnBody::Block(stmts) => collect_modified_vars_in_stmts(stmts, &mut modified),
    }
    modified.contains("self")
}

fn collect_modified_vars_in_stmts(stmts: &[Stmt], out: &mut HashSet<String>) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Expr(e) => collect_modified_vars_in_expr(e, out),
            StmtKind::TypedLet { name, value, .. } => {
                out.insert(name.clone());
                collect_modified_vars_in_expr(value, out);
            }
            StmtKind::Assign { target, value, .. } => {
                collect_modified_vars_in_expr(value, out);
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let Some(root) = extract_root_ident(lhs) {
                            out.insert(root);
                        }
                        collect_modified_vars_in_expr(lhs, out);
                    }
                    AssignTarget::Tuple(names) => {
                        for n in names {
                            out.insert(n.clone());
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for lhs in targets {
                            if let Some(root) = extract_root_ident(lhs) {
                                out.insert(root);
                            }
                            collect_modified_vars_in_expr(lhs, out);
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        for (_, local) in fields {
                            out.insert(local.clone());
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(e) = value {
                    collect_modified_vars_in_expr(e, out);
                }
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    collect_modified_vars_in_expr(c, out);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    collect_modified_vars_in_expr(c, out);
                }
            }
            StmtKind::While { cond, body, .. } => {
                collect_modified_vars_in_expr(cond, out);
                collect_modified_vars_in_stmts(body, out);
            }
            StmtKind::For { iter, body, .. } => {
                collect_modified_vars_in_expr(iter, out);
                collect_modified_vars_in_stmts(body, out);
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                collect_modified_vars_in_stmts(body, out);
            }
        }
    }
}

fn collect_modified_vars_in_if(
    cond: &IfCond,
    then_branch: &[Stmt],
    elsifs: &[(IfCond, Vec<Stmt>)],
    else_branch: Option<&[Stmt]>,
    out: &mut HashSet<String>,
) {
    match cond {
        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
            collect_modified_vars_in_expr(e, out);
        }
    }
    collect_modified_vars_in_stmts(then_branch, out);
    for (c, b) in elsifs {
        match c {
            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                collect_modified_vars_in_expr(e, out);
            }
        }
        collect_modified_vars_in_stmts(b, out);
    }
    if let Some(eb) = else_branch {
        collect_modified_vars_in_stmts(eb, out);
    }
}

fn collect_modified_vars_in_expr(expr: &Expr, out: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => collect_modified_vars_in_if(cond, then_branch, elsifs, else_branch.as_deref(), out),
        ExprKind::Match { scrutinee, arms } => {
            collect_modified_vars_in_expr(scrutinee, out);
            for arm in arms {
                collect_modified_vars_in_stmts(&arm.body, out);
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            collect_modified_vars_in_expr(callee, out);
            if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                if field.ends_with('!') {
                    if let Some(root) = extract_root_ident(base) {
                        out.insert(root);
                    }
                }
            }
            for a in args {
                if let ExprKind::Unary {
                    op: UnaryOp::Mut,
                    expr: inner,
                } = &a.value.kind
                {
                    if let Some(root) = extract_root_ident(inner) {
                        out.insert(root);
                    }
                }
                collect_modified_vars_in_expr(&a.value, out);
            }
            if let Some(b) = block {
                collect_modified_vars_in_stmts(&b.body, out);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            collect_modified_vars_in_expr(left, out);
            collect_modified_vars_in_expr(right, out);
        }
        ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
            collect_modified_vars_in_expr(inner, out);
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            collect_modified_vars_in_expr(base, out);
        }
        ExprKind::Index { base, index } => {
            collect_modified_vars_in_expr(base, out);
            collect_modified_vars_in_expr(index, out);
        }
        ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
            for e in elems {
                collect_modified_vars_in_expr(e, out);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_modified_vars_in_expr(base, out);
            for (_, v) in updates {
                collect_modified_vars_in_expr(v, out);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                collect_modified_vars_in_expr(k, out);
                collect_modified_vars_in_expr(v, out);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    collect_modified_vars_in_expr(e, out);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_modified_vars_in_expr(s, out);
            }
            if let Some(e) = end {
                collect_modified_vars_in_expr(e, out);
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            collect_modified_vars_in_expr(expr, out);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    collect_modified_vars_in_expr(e, out);
                }
                OrFallback::Block(stmts) => collect_modified_vars_in_stmts(stmts, out),
                _ => {}
            }
        }
        ExprKind::TrustedBlock { body, .. } => {
            collect_modified_vars_in_stmts(body, out);
        }
        _ => {}
    }
}

fn stmts_can_return(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match &s.kind {
        StmtKind::Return { .. } => true,
        StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => expr_can_return(e),
        StmtKind::Assign { value, .. } => expr_can_return(value),
        StmtKind::While { cond, body, .. } => expr_can_return(cond) || stmts_can_return(body),
        StmtKind::For { iter, body, .. } => expr_can_return(iter) || stmts_can_return(body),
        StmtKind::Defer(body) => stmts_can_return(body),
        _ => false,
    })
}

fn if_cond_can_return(cond: &IfCond) -> bool {
    match cond {
        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => expr_can_return(e),
    }
}

fn expr_can_return(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Unary {
            op: UnaryOp::Try, ..
        } => true,
        ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => expr_can_return(inner),
        ExprKind::Binary { left, right, .. } => expr_can_return(left) || expr_can_return(right),
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            if_cond_can_return(cond)
                || stmts_can_return(then_branch)
                || elsifs
                    .iter()
                    .any(|(c, b)| if_cond_can_return(c) || stmts_can_return(b))
                || else_branch
                    .as_deref()
                    .map(stmts_can_return)
                    .unwrap_or(false)
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_can_return(scrutinee) || arms.iter().any(|a| stmts_can_return(&a.body))
        }
        ExprKind::OrControl { expr, fallback } => {
            expr_can_return(expr)
                || match fallback {
                    OrFallback::Return(_) => true,
                    OrFallback::Expr(e) => expr_can_return(e),
                    OrFallback::Block(stmts) => stmts_can_return(stmts),
                    OrFallback::Break | OrFallback::Next => false,
                }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            expr_can_return(callee)
                || args.iter().any(|a| expr_can_return(&a.value))
                || block
                    .as_ref()
                    .map(|b| stmts_can_return(&b.body))
                    .unwrap_or(false)
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => expr_can_return(base),
        ExprKind::Index { base, index } => expr_can_return(base) || expr_can_return(index),
        ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
            elems.iter().any(expr_can_return)
        }
        ExprKind::StructUpdate { base, updates } => {
            expr_can_return(base) || updates.iter().any(|(_, v)| expr_can_return(v))
        }
        ExprKind::MapLit(entries) => entries
            .iter()
            .any(|(k, v)| expr_can_return(k) || expr_can_return(v)),
        ExprKind::Range { start, end, .. } => {
            start.as_deref().map(expr_can_return).unwrap_or(false)
                || end.as_deref().map(expr_can_return).unwrap_or(false)
        }
        ExprKind::InterpolatedString(parts) => parts.iter().any(|p| match p {
            StringPart::Expr(e) => expr_can_return(e),
            StringPart::Literal(_) => false,
        }),
        ExprKind::TrustedBlock { body, .. } => stmts_can_return(body),
        _ => false,
    }
}

fn can_reach(
    graph: &HashMap<String, Vec<(String, Span)>>,
    from: &str,
    target: &str,
    visited: &mut HashSet<String>,
) -> bool {
    if from == target {
        return true;
    }
    if !visited.insert(from.to_string()) {
        return false;
    }
    if let Some(edges) = graph.get(from) {
        for (next, _) in edges {
            if can_reach(graph, next, target, visited) {
                return true;
            }
        }
    }
    false
}

pub fn parse_int_lit(raw: &str) -> BigInt {
    // Strip known type suffixes (e.g. `_u8`, `_i64`, `_u64`, `_usize`, etc.)
    let suffixes = [
        "_i128", "_u128", "_i64", "_u64", "_i32", "_u32", "_i16", "_u16", "_i8", "_u8",
        "_isize", "_usize", "_size",
    ];
    let mut s = raw.trim();
    for suf in suffixes {
        if let Some(stripped) = s.strip_suffix(suf) {
            s = stripped;
            break;
        }
    }
    let cleaned: String = s.chars().filter(|&c| c != '_').collect();
    if let Some(hex) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        BigInt::parse_radix(hex, 16).unwrap_or_else(BigInt::zero)
    } else if let Some(bin) = cleaned
        .strip_prefix("0b")
        .or_else(|| cleaned.strip_prefix("0B"))
    {
        BigInt::parse_radix(bin, 2).unwrap_or_else(BigInt::zero)
    } else if let Some(oct) = cleaned
        .strip_prefix("0o")
        .or_else(|| cleaned.strip_prefix("0O"))
    {
        BigInt::parse_radix(oct, 8).unwrap_or_else(BigInt::zero)
    } else {
        BigInt::parse_radix(&cleaned, 10).unwrap_or_else(BigInt::zero)
    }
}
