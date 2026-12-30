use std::collections::{HashMap, HashSet};
use std::fmt;

use demantoid_ast::Span;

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
    StructLit {
        name: String,
        fields: Vec<(String, VirExpr)>,
    },
    Ctor {
        tag: String,
        args: Vec<VirExpr>,
    },
    IsVariant {
        expr: Box<VirExpr>,
        tag: String,
    },
    CtorArg {
        expr: Box<VirExpr>,
        tag: String,
        index: usize,
    },
    Select {
        array: Box<VirExpr>,
        index: Box<VirExpr>,
    },
    Store {
        array: Box<VirExpr>,
        index: Box<VirExpr>,
        value: Box<VirExpr>,
    },
    ForallRange {
        var: String,
        lo: Box<VirExpr>,
        hi: Box<VirExpr>,
        body: Box<VirExpr>,
    },
    CountBool {
        array: Box<VirExpr>,
        len: Box<VirExpr>,
        target: bool,
    },
    SeqSum {
        array: Box<VirExpr>,
        len: Box<VirExpr>,
        field: Option<String>,
    },
    FnCall {
        name: String,
        args: Vec<VirExpr>,
    },
    /// Uninterpreted / opaque expression (conservatively treated as an arbitrary fresh value)
    Opaque(String),
}

#[allow(clippy::should_implement_trait)]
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

    pub fn ctor(tag: impl Into<String>, args: Vec<VirExpr>) -> Self {
        VirExpr::Ctor {
            tag: tag.into(),
            args,
        }
    }

    pub fn is_variant(expr: VirExpr, tag: impl Into<String>) -> Self {
        VirExpr::IsVariant {
            expr: Box::new(expr),
            tag: tag.into(),
        }
    }

    pub fn ctor_arg(expr: VirExpr, tag: impl Into<String>, index: usize) -> Self {
        VirExpr::CtorArg {
            expr: Box::new(expr),
            tag: tag.into(),
            index,
        }
    }

    pub fn select(array: VirExpr, index: VirExpr) -> Self {
        VirExpr::Select {
            array: Box::new(array),
            index: Box::new(index),
        }
    }

    pub fn store(array: VirExpr, index: VirExpr, value: VirExpr) -> Self {
        VirExpr::Store {
            array: Box::new(array),
            index: Box::new(index),
            value: Box::new(value),
        }
    }

    fn collect_free_vars(&self, bound: &mut HashSet<String>, out: &mut HashSet<String>) {
        match self {
            VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Opaque(_) => {}
            VirExpr::Var(name) => {
                if !bound.contains(name) {
                    out.insert(name.clone());
                }
            }
            VirExpr::Neg(a)
            | VirExpr::Not(a)
            | VirExpr::Field { base: a, .. }
            | VirExpr::IsVariant { expr: a, .. }
            | VirExpr::CtorArg { expr: a, .. } => {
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
            VirExpr::StructLit { fields, .. } => {
                for (_, v) in fields {
                    v.collect_free_vars(bound, out);
                }
            }
            VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
                for a in args {
                    a.collect_free_vars(bound, out);
                }
            }
            VirExpr::Select { array, index } => {
                array.collect_free_vars(bound, out);
                index.collect_free_vars(bound, out);
            }
            VirExpr::Store {
                array,
                index,
                value,
            } => {
                array.collect_free_vars(bound, out);
                index.collect_free_vars(bound, out);
                value.collect_free_vars(bound, out);
            }
            VirExpr::ForallRange { var, lo, hi, body } => {
                lo.collect_free_vars(bound, out);
                hi.collect_free_vars(bound, out);
                let inserted = bound.insert(var.clone());
                body.collect_free_vars(bound, out);
                if inserted {
                    bound.remove(var);
                }
            }
            VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
                array.collect_free_vars(bound, out);
                len.collect_free_vars(bound, out);
            }
        }
    }

    fn collect_all_vars(&self, out: &mut HashSet<String>) {
        match self {
            VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Opaque(_) => {}
            VirExpr::Var(name) => {
                out.insert(name.clone());
            }
            VirExpr::Neg(a)
            | VirExpr::Not(a)
            | VirExpr::Field { base: a, .. }
            | VirExpr::IsVariant { expr: a, .. }
            | VirExpr::CtorArg { expr: a, .. } => {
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
            VirExpr::StructLit { fields, .. } => {
                for (_, v) in fields {
                    v.collect_all_vars(out);
                }
            }
            VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
                for a in args {
                    a.collect_all_vars(out);
                }
            }
            VirExpr::Select { array, index } => {
                array.collect_all_vars(out);
                index.collect_all_vars(out);
            }
            VirExpr::Store {
                array,
                index,
                value,
            } => {
                array.collect_all_vars(out);
                index.collect_all_vars(out);
                value.collect_all_vars(out);
            }
            VirExpr::ForallRange { var, lo, hi, body } => {
                out.insert(var.clone());
                lo.collect_all_vars(out);
                hi.collect_all_vars(out);
                body.collect_all_vars(out);
            }
            VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
                array.collect_all_vars(out);
                len.collect_all_vars(out);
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
            VirExpr::StructLit { name, fields } => VirExpr::StructLit {
                name: name.clone(),
                fields: fields
                    .iter()
                    .map(|(f, v)| (f.clone(), v.substitute(subst)))
                    .collect(),
            },
            VirExpr::Ctor { tag, args } => VirExpr::Ctor {
                tag: tag.clone(),
                args: args.iter().map(|a| a.substitute(subst)).collect(),
            },
            VirExpr::IsVariant { expr, tag } => VirExpr::IsVariant {
                expr: Box::new(expr.substitute(subst)),
                tag: tag.clone(),
            },
            VirExpr::CtorArg { expr, tag, index } => VirExpr::CtorArg {
                expr: Box::new(expr.substitute(subst)),
                tag: tag.clone(),
                index: *index,
            },
            VirExpr::Select { array, index } => VirExpr::Select {
                array: Box::new(array.substitute(subst)),
                index: Box::new(index.substitute(subst)),
            },
            VirExpr::Store {
                array,
                index,
                value,
            } => VirExpr::Store {
                array: Box::new(array.substitute(subst)),
                index: Box::new(index.substitute(subst)),
                value: Box::new(value.substitute(subst)),
            },
            VirExpr::ForallRange { var, lo, hi, body } => {
                let new_lo = lo.substitute(subst);
                let new_hi = hi.substitute(subst);
                let mut inner_subst = subst.clone();
                inner_subst.remove(var);
                if inner_subst.is_empty() {
                    return VirExpr::ForallRange {
                        var: var.clone(),
                        lo: Box::new(new_lo),
                        hi: Box::new(new_hi),
                        body: body.clone(),
                    };
                }
                let mut subst_fv = HashSet::new();
                for v in inner_subst.values() {
                    v.collect_free_vars(&mut HashSet::new(), &mut subst_fv);
                }
                if subst_fv.contains(var) {
                    let mut used = subst_fv;
                    body.collect_all_vars(&mut used);
                    for k in inner_subst.keys() {
                        used.insert(k.clone());
                    }
                    let mut idx = 0usize;
                    let fresh = loop {
                        let cand = format!("{var}__q{idx}");
                        if !used.contains(&cand) {
                            break cand;
                        }
                        idx += 1;
                    };
                    let mut rename = HashMap::new();
                    rename.insert(var.clone(), VirExpr::Var(fresh.clone()));
                    let renamed_body = body.substitute(&rename);
                    let new_body = renamed_body.substitute(&inner_subst);
                    VirExpr::ForallRange {
                        var: fresh,
                        lo: Box::new(new_lo),
                        hi: Box::new(new_hi),
                        body: Box::new(new_body),
                    }
                } else {
                    VirExpr::ForallRange {
                        var: var.clone(),
                        lo: Box::new(new_lo),
                        hi: Box::new(new_hi),
                        body: Box::new(body.substitute(&inner_subst)),
                    }
                }
            }
            VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
                array: Box::new(array.substitute(subst)),
                len: Box::new(len.substitute(subst)),
                target: *target,
            },
            VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
                array: Box::new(array.substitute(subst)),
                len: Box::new(len.substitute(subst)),
                field: field.clone(),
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
            VirExpr::StructLit { name, fields } => {
                write!(f, "{name}(")?;
                for (i, (k, v)) in fields.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{k}: {v}")?;
                }
                write!(f, ")")
            }
            VirExpr::Ctor { tag, args } => {
                if args.is_empty() {
                    write!(f, "{tag}")
                } else {
                    write!(f, "{tag}(")?;
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            write!(f, ", ")?;
                        }
                        write!(f, "{a}")?;
                    }
                    write!(f, ")")
                }
            }
            VirExpr::IsVariant { expr, tag } => write!(f, "is_{tag}({expr})"),
            VirExpr::CtorArg { expr, tag, index } => write!(f, "arg_{tag}_{index}({expr})"),
            VirExpr::Select { array, index } => write!(f, "select({array}, {index})"),
            VirExpr::Store {
                array,
                index,
                value,
            } => write!(f, "store({array}, {index}, {value})"),
            VirExpr::ForallRange { var, lo, hi, body } => {
                write!(f, "(forall {var} in {lo}..{hi}: {body})")
            }
            VirExpr::CountBool { array, len, target } => {
                write!(f, "count_bool({array}, {len}, {target})")
            }
            VirExpr::SeqSum { array, len, field } => match field {
                Some(fld) => write!(f, "seq_sum({array}, {len}, .{fld})"),
                None => write!(f, "seq_sum({array}, {len})"),
            },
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
    StructInvariant { struct_name: String },
    LoopInvariantInit,
    LoopInvariantPreserve,
    LoopDecreases,
    ProofLemma { lemma: String },
    GpuBoundsSafe,
    GpuBarrierConvergent,
    GpuDataRaceFree { slice_name: String },
}

#[derive(Debug, Clone)]
pub struct VirFnSpecProfile {
    pub fn_name: String,
    pub span: Span,
    pub params: Vec<(String, VirType)>,
    pub pre_assumptions: Vec<VirExpr>,
    pub has_explicit_requires: bool,
    pub ret_binding: String,
    pub ret_ty: VirType,
    pub post_params: Vec<(String, VirType)>,
    pub post_type_bounds: Vec<VirExpr>,
    pub ensures_clauses: Vec<(Span, VirExpr)>,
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
    pub spec_profiles: Vec<VirFnSpecProfile>,
    pub fn_source_files: HashMap<String, std::path::PathBuf>,
}
