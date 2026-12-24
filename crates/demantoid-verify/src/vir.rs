use std::cell::{Cell, RefCell};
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

#[derive(Debug, Clone)]
struct ExtraCheck {
    name_suffix: String,
    kind: ObligationKind,
    extra_params: Vec<(String, VirType)>,
    guards: Vec<VirExpr>,
    goal: VirExpr,
    span: Span,
}

#[derive(Default)]
struct CheckCollector {
    divs: Vec<DivCheck>,
    calls: Vec<CallCheck>,
    casts: Vec<CastCheck>,
    extra: Vec<ExtraCheck>,
    callees_seen: Vec<(String, Span)>,
}

type CpsCont<'c> =
    dyn Fn(VirExpr, Option<&Expr>, &HashMap<String, VirExpr>, &HashMap<String, Ty>) -> VirExpr + 'c;
type EnvCont<'c> = dyn Fn(&HashMap<String, VirExpr>) -> VirExpr + 'c;

struct LoopKont<'c> {
    on_break: &'c CpsCont<'c>,
    on_next: &'c CpsCont<'c>,
}

struct StructInvTarget<'a> {
    field_path: Vec<String>,
    struct_name: String,
    struct_ty: TypeExpr,
    outer_const_env: HashMap<String, VirExpr>,
    const_env: HashMap<String, VirExpr>,
    const_types: HashMap<String, Ty>,
    inv_expr: &'a Expr,
    is_view: bool,
}

struct FnEntry<'a> {
    decl: &'a FnDecl,
    full_name: String,
    bare_name: Option<String>,
    owner_ty: Option<&'a TypeExpr>,
    impl_generics: &'a [GenericParam],
}

pub struct VirLowerer<'a> {
    checked: &'a CheckedProgram,
    refinements: HashMap<String, Expr>,
    structs: HashMap<String, StructDecl>,
    enums: HashMap<String, EnumDecl>,
    consts: HashMap<String, (TypeExpr, Expr)>,
    module_consts: HashMap<(String, String), (TypeExpr, Expr)>,
    known_modules: HashSet<String>,
    fn_summaries: HashMap<String, VirFnSummary>,
    fn_param_info: HashMap<String, Vec<(String, ParamMode, Option<Expr>)>>,
    fn_decreases: HashMap<String, Vec<VirExpr>>,
    verified_fns: HashSet<String>,
    mutating_self_fns: HashSet<String>,
    current_var_type_exprs: RefCell<HashMap<String, TypeExpr>>,
    current_const_env: RefCell<HashMap<String, VirExpr>>,
    in_bool_obligation_cps: Cell<bool>,
    in_spec_fn: Cell<bool>,
    tmp_counter: Cell<usize>,
}

impl<'a> VirLowerer<'a> {
    pub fn new(checked: &'a CheckedProgram) -> Self {
        let mut refinements = HashMap::new();
        let mut structs = HashMap::new();
        let mut enums = HashMap::new();
        let mut consts = HashMap::new();
        let mut module_consts = HashMap::new();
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

        #[allow(clippy::too_many_arguments)]
        fn collect_decls(
            items: &[Item],
            mod_name: Option<&str>,
            refinements: &mut HashMap<String, Expr>,
            structs: &mut HashMap<String, StructDecl>,
            enums: &mut HashMap<String, EnumDecl>,
            consts: &mut HashMap<String, (TypeExpr, Expr)>,
            module_consts: &mut HashMap<(String, String), (TypeExpr, Expr)>,
            known_modules: &mut HashSet<String>,
        ) {
            for item in items {
                match &item.kind {
                    ItemKind::Module(m) => {
                        known_modules.insert(m.name.clone());
                        collect_decls(
                            &m.items,
                            Some(&m.name),
                            refinements,
                            structs,
                            enums,
                            consts,
                            module_consts,
                            known_modules,
                        );
                    }
                    ItemKind::TypeAlias(ta) => {
                        if let Some(pred) = &ta.refinement {
                            refinements.insert(ta.name.clone(), pred.clone());
                        }
                    }
                    ItemKind::Struct(st) => {
                        structs.insert(st.name.clone(), st.clone());
                    }
                    ItemKind::Enum(en) => {
                        enums.insert(en.name.clone(), en.clone());
                    }
                    ItemKind::Const(c) => {
                        consts.insert(c.name.clone(), (c.ty.clone(), c.value.clone()));
                        if let Some(m) = mod_name {
                            module_consts.insert(
                                (m.to_string(), c.name.clone()),
                                (c.ty.clone(), c.value.clone()),
                            );
                        }
                    }
                    _ => {}
                }
            }
        }

        for p in &checked.imported_programs {
            collect_decls(
                &p.items,
                p.module.as_deref(),
                &mut refinements,
                &mut structs,
                &mut enums,
                &mut consts,
                &mut module_consts,
                &mut known_modules,
            );
        }
        collect_decls(
            &checked.program.items,
            checked.program.module.as_deref(),
            &mut refinements,
            &mut structs,
            &mut enums,
            &mut consts,
            &mut module_consts,
            &mut known_modules,
        );

        Self {
            checked,
            refinements,
            structs,
            enums,
            consts,
            module_consts,
            known_modules,
            fn_summaries: HashMap::new(),
            fn_param_info: HashMap::new(),
            fn_decreases: HashMap::new(),
            verified_fns: HashSet::new(),
            mutating_self_fns: HashSet::new(),
            current_var_type_exprs: RefCell::new(HashMap::new()),
            current_const_env: RefCell::new(HashMap::new()),
            in_bool_obligation_cps: Cell::new(false),
            in_spec_fn: Cell::new(false),
            tmp_counter: Cell::new(0),
        }
    }

    fn collect_fn_entries<'b>(
        items: &'b [Item],
        mod_prefix: Option<&str>,
        out: &mut Vec<FnEntry<'b>>,
    ) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => {
                    let nested = match mod_prefix {
                        Some(p) => format!("{p}.{}", m.name),
                        None => m.name.clone(),
                    };
                    Self::collect_fn_entries(&m.items, Some(&nested), out);
                }
                ItemKind::Fn(f) => {
                    let full_name = match mod_prefix {
                        Some(p) => format!("{p}::{}", f.name),
                        None => f.name.clone(),
                    };
                    let bare_name = mod_prefix.map(|_| f.name.clone());
                    out.push(FnEntry {
                        decl: f,
                        full_name,
                        bare_name,
                        owner_ty: None,
                        impl_generics: &[],
                    });
                }
                ItemKind::Impl(im) => {
                    let target = format_type_owner(&im.target_ty);
                    for m in &im.methods {
                        out.push(FnEntry {
                            decl: m,
                            full_name: format!("{target}.{}", m.name),
                            bare_name: None,
                            owner_ty: Some(&im.target_ty),
                            impl_generics: &im.generics,
                        });
                    }
                }
                ItemKind::Extend(ex) => {
                    let target = format_type_owner(&ex.target_ty);
                    for m in &ex.methods {
                        out.push(FnEntry {
                            decl: m,
                            full_name: format!("{target}.{}", m.name),
                            bare_name: None,
                            owner_ty: Some(&ex.target_ty),
                            impl_generics: &[],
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
            Self::collect_fn_entries(&p.items, p.module.as_deref(), &mut all_entries);
        }
        let local_start = all_entries.len();
        Self::collect_fn_entries(&self.checked.program.items, None, &mut all_entries);

        // Pass 0: compute the transitive fixed-point closure of methods that mutate `self`
        // (either directly via `@field = ...` / `!` methods, or transitively by calling
        // another mutating method on `self` or a field of `self`, even without `!` suffix).
        for entry in &all_entries {
            let f = entry.decl;
            if entry.owner_ty.is_some()
                && (f.name.ends_with('!') || body_mutates_field_ref(f.body.as_ref()))
            {
                self.mutating_self_fns.insert(entry.full_name.clone());
                self.mutating_self_fns.insert(f.name.clone());
            }
        }
        loop {
            let mut changed = false;
            for entry in &all_entries {
                if entry.owner_ty.is_none() || self.mutating_self_fns.contains(&entry.full_name) {
                    continue;
                }
                if let Some(body) = entry.decl.body.as_ref() {
                    if body_calls_mutating_self_fn(body, &self.mutating_self_fns) {
                        self.mutating_self_fns.insert(entry.full_name.clone());
                        self.mutating_self_fns.insert(entry.decl.name.clone());
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }

        // Pass 1: build summaries for all verified/total/spec functions (and contracted/trusted fns for call-site requires)
        let mut bare_seen: HashSet<String> = HashSet::new();
        let mut bare_collided: HashSet<String> = HashSet::new();
        for entry in &all_entries[local_start..] {
            if entry.bare_name.is_none() {
                bare_seen.insert(entry.full_name.clone());
            }
        }
        for entry in &all_entries {
            let f = entry.decl;
            let is_spec = f.modifiers.is_spec;
            let is_verifiable = (f.modifiers.is_verified || f.modifiers.is_total)
                && f.modifiers.trusted_reason.is_none();
            if (is_verifiable || is_spec) && f.body.is_some() {
                self.verified_fns.insert(entry.full_name.clone());
            }
            let is_trusted_contracted = f.modifiers.trusted_reason.is_some()
                && (!f.contracts.is_empty() || self.has_refined_params(f));
            let has_requires = f
                .contracts
                .iter()
                .any(|c| matches!(c.kind, ContractKind::Requires))
                || self.has_refined_params(f);

            if is_verifiable || is_spec || is_trusted_contracted || has_requires {
                let (summary, param_info, decreases) = self.build_fn_summary(
                    entry,
                    is_verifiable || is_spec,
                    is_verifiable || is_spec || is_trusted_contracted,
                );
                self.fn_summaries
                    .insert(entry.full_name.clone(), summary.clone());
                self.fn_param_info
                    .insert(entry.full_name.clone(), param_info.clone());
                if !decreases.is_empty() {
                    self.fn_decreases
                        .insert(entry.full_name.clone(), decreases.clone());
                }
                // Register unambiguous bare alias for imported/nested free functions so unqualified
                // calls still resolve, while removing bare aliases on cross-module collisions!
                if let Some(bare) = &entry.bare_name {
                    if bare_seen.contains(bare) {
                        bare_collided.insert(bare.clone());
                        if !all_entries[local_start..]
                            .iter()
                            .any(|e| e.bare_name.is_none() && e.full_name == *bare)
                        {
                            self.fn_summaries.remove(bare);
                            self.fn_param_info.remove(bare);
                            self.fn_decreases.remove(bare);
                        }
                    } else if !bare_collided.contains(bare) {
                        bare_seen.insert(bare.clone());
                        self.fn_summaries.insert(bare.clone(), summary);
                        self.fn_param_info.insert(bare.clone(), param_info);
                        if !decreases.is_empty() {
                            self.fn_decreases.insert(bare.clone(), decreases);
                        }
                    }
                }
            }
        }

        // Pass 2: collect all proof obligations for local verified/total/spec functions with bodies
        let mut obligations = Vec::new();
        let mut call_graph: HashMap<String, Vec<(String, Span)>> = HashMap::new();
        let mut checked_in_graph: HashSet<String> = HashSet::new();
        let mut diagnostics = Vec::new();

        for entry in &all_entries[local_start..] {
            let f = entry.decl;
            let is_checked_fn =
                (f.modifiers.is_verified || f.modifiers.is_total || f.modifiers.is_spec)
                    && f.modifiers.trusted_reason.is_none();
            if is_checked_fn && f.body.is_some() {
                let prev_spec = self.in_spec_fn.replace(f.modifiers.is_spec);
                let callees_res = self.collect_fn_obligations(entry, &mut obligations);
                self.in_spec_fn.set(prev_spec);
                let mut callees = callees_res?;
                // Also record calls to unverified local helpers so mutual recursion
                // `verified f -> unverified g -> verified f` is caught even with `ensures true`!
                if let Some(body) = &f.body {
                    let mut all_body_callees = Vec::new();
                    self.collect_all_callees_in_body(body, entry.owner_ty, &mut all_body_callees);
                    for (c, sp) in all_body_callees {
                        if !callees.iter().any(|(existing, _)| existing == &c) {
                            callees.push((c, sp));
                        }
                    }
                }
                checked_in_graph.insert(entry.full_name.clone());
                call_graph.insert(entry.full_name.clone(), callees);
            } else if let Some(body) = &f.body {
                // Record call edges through unverified local helpers so mutual recursion
                // `verified f -> unverified g -> verified f` is caught!
                let mut helper_callees = Vec::new();
                self.collect_all_callees_in_body(body, entry.owner_ty, &mut helper_callees);
                call_graph.insert(entry.full_name.clone(), helper_callees);
            }
        }

        // Check for unguarded recursion / mutual recursion cycles among verified/total/spec functions
        for (fn_name, callees) in &call_graph {
            if !checked_in_graph.contains(fn_name) {
                continue;
            }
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
                                "recursive verified/total/spec function `{fn_name}` requires a `decreases` termination measure"
                            ),
                            *span,
                        ));
                    }
                } else if can_reach(&call_graph, callee, fn_name, &mut HashSet::new()) {
                    diagnostics.push(Diagnostic::new(
                        format!(
                            "mutually recursive verified/total/spec cycle between `{fn_name}` and `{callee}` lacks a termination proof"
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
        match &ty.kind {
            TypeKind::Mut(inner) => self.resolve_type_expr_to_ty(inner),
            TypeKind::Optional(inner) => {
                let inner_ty = self.resolve_type_expr_to_ty(inner).unwrap_or(Ty::Unknown);
                Some(Ty::Option(Box::new(inner_ty)))
            }
            TypeKind::Named { path, args } => {
                let name = path.last().cloned().unwrap_or_default();
                if name.is_empty() {
                    return None;
                }
                match name.as_str() {
                    "Int128" | "I128" => Some(Ty::Int128),
                    "Int" | "Int64" | "ISize" => Some(Ty::Int64),
                    "Int32" => Some(Ty::Int32),
                    "Int16" => Some(Ty::Int16),
                    "Int8" => Some(Ty::Int8),
                    "UInt128" | "U128" => Some(Ty::UInt128),
                    "UInt" | "UInt64" | "Size" | "USize" => Some(Ty::UInt64),
                    "UInt32" => Some(Ty::UInt32),
                    "UInt16" => Some(Ty::UInt16),
                    "UInt8" => Some(Ty::UInt8),
                    "Bool" => Some(Ty::Bool),
                    "Unit" => Some(Ty::Unit),
                    "Float64" => Some(Ty::Float64),
                    "Float32" => Some(Ty::Float32),
                    "Float16" | "F16" => Some(Ty::Float16),
                    "BFloat16" | "BF16" => Some(Ty::BFloat16),
                    "Float8E4M3" | "F8E4M3" | "FP8" => Some(Ty::Float8E4M3),
                    "Float8E5M2" | "F8E5M2" => Some(Ty::Float8E5M2),
                    "Float4E2M1" | "F4E2M1" | "FP4" => Some(Ty::Float4E2M1),
                    "Float4x2" | "FP4x2" => Some(Ty::Float4x2),
                    "GpuSlice" | "DeviceSlice" => {
                        let elem = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Some(Ty::GpuSlice(Box::new(elem)))
                    }
                    "Bytes" => Some(Ty::Bytes),
                    "StrView" => Some(Ty::Str),
                    "String" => Some(Ty::String),
                    "Array" => {
                        let elem = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Some(Ty::Array(Box::new(elem)))
                    }
                    "FixedArray" => {
                        let elem = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Some(Ty::FixedArray(Box::new(elem), None))
                    }
                    "Option" => {
                        let elem = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Some(Ty::Option(Box::new(elem)))
                    }
                    "Result" => {
                        let ok = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        let err = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Some(Ty::Result(Box::new(ok), Box::new(err)))
                    }
                    _ if self.structs.contains_key(&name) => {
                        Some(Ty::Struct {
                            name,
                            is_view: false,
                        })
                    }
                    _ if self.enums.contains_key(&name) => {
                        Some(Ty::Enum(name))
                    }
                    _ => {
                        if let Some(aliased) = self.checked.type_aliases.get(&name) {
                            return Some(aliased.clone());
                        }
                        if name
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_uppercase())
                        {
                            return Some(Ty::TypeParam(name));
                        }
                        None
                    }
                }
            }
            _ => None,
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

    fn int_range_for_ty(ty: &Ty) -> Option<(BigInt, BigInt)> {
        match ty.base_ty() {
            Ty::UInt128 => Some((BigInt::zero(), BigInt::from_u128(u128::MAX))),
            Ty::Int128 => Some((BigInt::from_i128(i128::MIN), BigInt::from_i128(i128::MAX))),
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

    fn int_bounds_for_ty(ty: &Ty, var_expr: &VirExpr) -> Option<VirExpr> {
        let (lo, hi) = Self::int_range_for_ty(ty)?;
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
            Ty::Int128 => Some(BigInt::from_i128(i128::MIN)),
            Ty::UInt8 | Ty::UInt16 | Ty::UInt32 | Ty::UInt64 | Ty::UInt128 => None,
            _ => Some(i64_min()),
        }
    }

    fn is_unsigned_ty(ty: &Ty) -> bool {
        matches!(
            ty.base_ty(),
            Ty::UInt8 | Ty::UInt16 | Ty::UInt32 | Ty::UInt64 | Ty::UInt128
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

    fn type_bounds_for(
        &self,
        var_expr: &VirExpr,
        ty: &TypeExpr,
        outer_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
    ) -> Vec<VirExpr> {
        let mut out = Vec::new();
        let mut visited_structs = HashSet::new();
        self.type_bounds_for_rec(
            var_expr,
            ty,
            outer_env,
            outer_types,
            &mut out,
            &mut visited_structs,
        );
        out
    }

    fn const_generic_subst_for_type(
        &self,
        st: &StructDecl,
        ty: &TypeExpr,
        outer_const_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
    ) -> HashMap<String, VirExpr> {
        let mut map = HashMap::new();
        let type_args = match &ty.kind {
            TypeKind::Named { args, .. } => args.as_slice(),
            TypeKind::Mut(inner) => match &inner.kind {
                TypeKind::Named { args, .. } => args.as_slice(),
                _ => &[],
            },
            _ => &[],
        };
        for (idx, gparam) in st.generics.iter().enumerate() {
            if let GenericParam::Const { name, .. } = gparam {
                if let Some(arg) = type_args.get(idx) {
                    if let Some(val) =
                        self.lower_const_type_arg_strict(arg, outer_const_env, outer_types)
                    {
                        map.insert(name.clone(), val);
                    }
                } else if let Some(val) = outer_const_env.get(name) {
                    map.insert(name.clone(), val.clone());
                }
            }
        }
        map
    }

    /// Lower a const generic type argument strictly against `const_env` and module `consts`,
    /// returning `None` if it references any unbound/unknown identifier (preventing caller-var capture).
    fn lower_const_type_arg_strict(
        &self,
        arg: &TypeArg,
        const_env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> Option<VirExpr> {
        match arg {
            TypeArg::ConstExpr(e) => {
                if !self.expr_idents_bound_in(e, const_env) {
                    return None;
                }
                Some(self.lower_expr_internal(e, None, const_env, var_types))
            }
            TypeArg::Type(TypeExpr {
                kind: TypeKind::Named { path, args },
                ..
            }) if args.is_empty() && path.len() == 1 => {
                let ident = &path[0];
                if let Some(v) = const_env.get(ident) {
                    Some(v.clone())
                } else if let Some((_, const_expr)) = self.consts.get(ident) {
                    Some(self.lower_expr_internal(
                        const_expr,
                        None,
                        &HashMap::new(),
                        &HashMap::new(),
                    ))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn extract_dotted_mod_path(expr: &Expr) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.clone()),
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => Some(format!("{}.{field}", Self::extract_dotted_mod_path(base)?)),
            _ => None,
        }
    }

    fn resolve_module_const<'b>(
        &'b self,
        base: &Expr,
        field: &str,
        env: Option<&HashMap<String, VirExpr>>,
        var_types: Option<&HashMap<String, Ty>>,
    ) -> Option<(String, &'b (TypeExpr, Expr))> {
        let dotted = Self::extract_dotted_mod_path(base)?;
        let root = dotted.split('.').next().unwrap_or("");
        if env.is_some_and(|e| e.contains_key(root))
            || var_types.is_some_and(|vt| vt.contains_key(root))
        {
            return None;
        }
        let target_mod = self
            .checked
            .import_aliases
            .get(&dotted)
            .cloned()
            .or_else(|| {
                if self.known_modules.contains(&dotted) {
                    Some(dotted.clone())
                } else {
                    None
                }
            })?;
        self.module_consts
            .get(&(target_mod.clone(), field.to_string()))
            .map(|c| (format!("{target_mod}.{field}"), c))
    }

    fn expr_idents_bound_in(&self, expr: &Expr, env: &HashMap<String, VirExpr>) -> bool {
        match &expr.kind {
            ExprKind::IntLit(_) | ExprKind::BoolLit(_) | ExprKind::Nil => true,
            ExprKind::Ident(name) => env.contains_key(name) || self.consts.contains_key(name),
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => self.resolve_module_const(base, field, Some(env), None).is_some(),
            ExprKind::Unary { expr: inner, .. } => self.expr_idents_bound_in(inner, env),
            ExprKind::Binary { left, right, .. } => {
                self.expr_idents_bound_in(left, env) && self.expr_idents_bound_in(right, env)
            }
            _ => false,
        }
    }

    fn struct_invariants_for(
        &self,
        var_expr: &VirExpr,
        ty: &TypeExpr,
        outer_const_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
    ) -> Vec<(String, Span, VirExpr)> {
        let raw_name = self.resolve_type_name(ty);
        let Some(st) = self.structs.get(&raw_name) else {
            return Vec::new();
        };
        if st.invariants.is_empty() {
            return Vec::new();
        }
        let mut inv_env = self.const_generic_subst_for_type(st, ty, outer_const_env, outer_types);
        inv_env.insert("self".to_string(), var_expr.clone());
        let mut inv_types = outer_types.clone();
        inv_types.insert(
            "self".to_string(),
            Ty::Struct {
                name: raw_name.clone(),
                is_view: st.is_view,
            },
        );
        for g in &st.generics {
            if let GenericParam::Const {
                name, ty: gty, ..
            } = g
            {
                if let Some(t) = self.resolve_type_expr_to_ty(gty) {
                    inv_types.insert(name.clone(), t);
                }
            }
        }
        // Temporarily scope `self`'s TypeExpr and const env so `@arr.view.count(...)` inside
        // the invariant resolves const generics from `ty`, never from caller variables.
        let prev_vte = self.current_var_type_exprs.borrow().clone();
        let prev_cenv = self.current_const_env.borrow().clone();
        {
            let mut vte = self.current_var_type_exprs.borrow_mut();
            vte.insert("self".to_string(), ty.clone());
        }
        *self.current_const_env.borrow_mut() = outer_const_env.clone();

        let res = st
            .invariants
            .iter()
            .map(|inv| {
                (
                    raw_name.clone(),
                    inv.span,
                    self.lower_expr_internal(inv, Some(var_expr), &inv_env, &inv_types),
                )
            })
            .collect();

        *self.current_var_type_exprs.borrow_mut() = prev_vte;
        *self.current_const_env.borrow_mut() = prev_cenv;
        res
    }

    /// Recursively collect all direct and nested struct invariants for `var_expr: ty`.
    fn collect_all_struct_invariants_for(
        &self,
        var_expr: &VirExpr,
        ty: &TypeExpr,
        outer_const_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
        out: &mut Vec<(String, Span, VirExpr)>,
        visited_structs: &mut HashSet<String>,
    ) {
        if let TypeKind::Mut(inner) = &ty.kind {
            self.collect_all_struct_invariants_for(
                var_expr,
                inner,
                outer_const_env,
                outer_types,
                out,
                visited_structs,
            );
            return;
        }
        let raw_name = self.resolve_type_name(ty);
        let Some(st) = self.structs.get(&raw_name) else {
            return;
        };
        if !visited_structs.insert(raw_name.clone()) {
            return;
        }
        out.extend(self.struct_invariants_for(var_expr, ty, outer_const_env, outer_types));
        let st_const_env = self.const_generic_subst_for_type(st, ty, outer_const_env, outer_types);
        for field in &st.fields {
            let fexpr = VirExpr::Field {
                base: Box::new(var_expr.clone()),
                field: field.name.clone(),
            };
            self.collect_all_struct_invariants_for(
                &fexpr,
                &field.ty,
                &st_const_env,
                outer_types,
                out,
                visited_structs,
            );
        }
        visited_structs.remove(&raw_name);
    }

    /// Collect all direct and nested `StructInvTarget`s for exit-invariant checking of a struct value.
    fn collect_struct_inv_targets<'b>(
        &'b self,
        ty: &TypeExpr,
        outer_const_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
        field_path: &mut Vec<String>,
        visited_structs: &mut HashSet<String>,
        out: &mut Vec<StructInvTarget<'b>>,
    ) {
        if let TypeKind::Mut(inner) = &ty.kind {
            self.collect_struct_inv_targets(
                inner,
                outer_const_env,
                outer_types,
                field_path,
                visited_structs,
                out,
            );
            return;
        }
        let raw_name = self.resolve_type_name(ty);
        let Some(st) = self.structs.get(&raw_name) else {
            return;
        };
        if !visited_structs.insert(raw_name.clone()) {
            return;
        }
        let st_const_env = self.const_generic_subst_for_type(st, ty, outer_const_env, outer_types);
        let mut st_const_types = HashMap::new();
        for g in &st.generics {
            if let GenericParam::Const {
                name, ty: gty, ..
            } = g
            {
                if let Some(t) = self.resolve_type_expr_to_ty(gty) {
                    st_const_types.insert(name.clone(), t);
                }
            }
        }
        for inv_expr in &st.invariants {
            out.push(StructInvTarget {
                field_path: field_path.clone(),
                struct_name: raw_name.clone(),
                struct_ty: ty.clone(),
                outer_const_env: outer_const_env.clone(),
                const_env: st_const_env.clone(),
                const_types: st_const_types.clone(),
                inv_expr,
                is_view: st.is_view,
            });
        }
        for field in &st.fields {
            field_path.push(field.name.clone());
            self.collect_struct_inv_targets(
                &field.ty,
                &st_const_env,
                outer_types,
                field_path,
                visited_structs,
                out,
            );
            field_path.pop();
        }
        visited_structs.remove(&raw_name);
    }

    fn type_has_any_struct_invariants(
        &self,
        ty: &TypeExpr,
        visited: &mut HashSet<String>,
    ) -> bool {
        if let TypeKind::Mut(inner) = &ty.kind {
            return self.type_has_any_struct_invariants(inner, visited);
        }
        let raw_name = self.resolve_type_name(ty);
        let Some(st) = self.structs.get(&raw_name) else {
            return false;
        };
        if !visited.insert(raw_name.clone()) {
            return false;
        }
        let has = !st.invariants.is_empty()
            || st
                .fields
                .iter()
                .any(|f| self.type_has_any_struct_invariants(&f.ty, visited));
        visited.remove(&raw_name);
        has
    }

    fn type_bounds_for_rec(
        &self,
        var_expr: &VirExpr,
        ty: &TypeExpr,
        outer_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
        out: &mut Vec<VirExpr>,
        visited_structs: &mut HashSet<String>,
    ) {
        // Optional `T?` domain axiom: value is either `Some(_)` or `None`
        if matches!(ty.kind, TypeKind::Optional(_)) {
            out.push(VirExpr::or(
                VirExpr::is_variant(var_expr.clone(), "Some"),
                VirExpr::is_variant(var_expr.clone(), "None"),
            ));
            return;
        }
        if let TypeKind::Mut(inner) = &ty.kind {
            self.type_bounds_for_rec(var_expr, inner, outer_env, outer_types, out, visited_structs);
            return;
        }
        let raw_name = self.resolve_type_name(ty);
        if raw_name.is_empty() {
            return;
        }
        match raw_name.as_str() {
            "Option" => {
                out.push(VirExpr::or(
                    VirExpr::is_variant(var_expr.clone(), "Some"),
                    VirExpr::is_variant(var_expr.clone(), "None"),
                ));
                return;
            }
            "Result" => {
                out.push(VirExpr::or(
                    VirExpr::is_variant(var_expr.clone(), "Ok"),
                    VirExpr::is_variant(var_expr.clone(), "Err"),
                ));
                return;
            }
            "Array" | "GpuSlice" | "DeviceSlice" | "Bytes" | "StrView" | "String" => {
                let sz = VirExpr::Field {
                    base: Box::new(var_expr.clone()),
                    field: "size".to_string(),
                };
                if let Some(b) = Self::int_bounds_for_ty(&Ty::UInt64, &sz) {
                    out.push(b);
                }
                return;
            }
            _ => {}
        }
        if let Some(en) = self.enums.get(&raw_name) {
            if !en.variants.is_empty() {
                let mut iter = en.variants.iter().map(|v| {
                    VirExpr::is_variant(var_expr.clone(), format!("{raw_name}::{}", v.name))
                });
                if let Some(first) = iter.next() {
                    out.push(iter.fold(first, VirExpr::or));
                }
            }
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
        // Emit field bounds and struct invariants for struct parameters (with cycle guard)
        if let Some(st) = self.structs.get(&raw_name) {
            if visited_structs.insert(raw_name.clone()) {
                let st_env = self.const_generic_subst_for_type(st, ty, outer_env, outer_types);
                for field in &st.fields {
                    let fexpr = VirExpr::Field {
                        base: Box::new(var_expr.clone()),
                        field: field.name.clone(),
                    };
                    self.type_bounds_for_rec(
                        &fexpr,
                        &field.ty,
                        &st_env,
                        outer_types,
                        out,
                        visited_structs,
                    );
                }
                for (_, _, inv_vir) in self.struct_invariants_for(var_expr, ty, outer_env, outer_types)
                {
                    out.push(inv_vir);
                }
                visited_structs.remove(&raw_name);
            }
        }
    }

    fn resolve_expr_type_and_const_env(
        &self,
        expr: &Expr,
        var_types: &HashMap<String, Ty>,
    ) -> Option<(TypeExpr, HashMap<String, VirExpr>)> {
        match &expr.kind {
            ExprKind::Ident(name) => {
                let ty = self.current_var_type_exprs.borrow().get(name)?.clone();
                let cenv = self.current_const_env.borrow().clone();
                Some((ty, cenv))
            }
            ExprKind::FieldRef(field) => {
                let self_ty = self.current_var_type_exprs.borrow().get("self")?.clone();
                let outer_cenv = self.current_const_env.borrow().clone();
                let sname = self.resolve_type_name(&self_ty);
                let st = self.structs.get(&sname)?;
                let st_cenv =
                    self.const_generic_subst_for_type(st, &self_ty, &outer_cenv, var_types);
                let fdecl = st.fields.iter().find(|f| f.name == *field)?;
                Some((fdecl.ty.clone(), st_cenv))
            }
            ExprKind::FieldAccess { base, field, .. } => {
                let (base_ty, base_cenv) = self.resolve_expr_type_and_const_env(base, var_types)?;
                let sname = self.resolve_type_name(&base_ty);
                let st = self.structs.get(&sname)?;
                let st_cenv =
                    self.const_generic_subst_for_type(st, &base_ty, &base_cenv, var_types);
                let fdecl = st.fields.iter().find(|f| f.name == *field)?;
                Some((fdecl.ty.clone(), st_cenv))
            }
            _ => None,
        }
    }

    fn array_len_expr(
        &self,
        arr_ast: &Expr,
        arr_vir: &VirExpr,
        _env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> VirExpr {
        // Resolve `FixedArray[T, CAP]` strictly from the receiver's `TypeExpr` and its
        // substituted const-generic environment (never capturing arbitrary caller variables!).
        if let Some((ty_expr, st_const_env)) =
            self.resolve_expr_type_and_const_env(arr_ast, var_types)
        {
            let inner_ty = match &ty_expr.kind {
                TypeKind::Mut(inner) => inner.as_ref(),
                _ => &ty_expr,
            };
            if let TypeKind::Named { path, args } = &inner_ty.kind {
                if path.last().map(String::as_str) == Some("FixedArray") {
                    if let Some(len_arg) = args.get(1) {
                        if let Some(len_vir) = self.lower_const_type_arg_strict(
                            len_arg,
                            &st_const_env,
                            var_types,
                        ) {
                            return len_vir;
                        }
                    }
                }
            }
        }
        VirExpr::Field {
            base: Box::new(arr_vir.clone()),
            field: "size".to_string(),
        }
    }

    fn maybe_wrap_optional(
        &self,
        val: VirExpr,
        ast_opt: Option<&Expr>,
        var_types: &HashMap<String, Ty>,
    ) -> VirExpr {
        if matches!(val, VirExpr::Ctor { ref tag, .. } if tag == "Some" || tag == "None") {
            return val;
        }
        if let Some(e) = ast_opt {
            if matches!(e.kind, ExprKind::Nil) {
                return val;
            }
            if matches!(e.kind, ExprKind::Ident(ref s) if s == "None") {
                return val;
            }
            if let Some(ty) = self.infer_expr_ty(e, var_types) {
                if matches!(ty.base_ty(), Ty::Option(_)) {
                    return val;
                }
                if !matches!(ty.base_ty(), Ty::Unknown) {
                    return VirExpr::ctor("Some", vec![val]);
                }
            }
        }
        if matches!(
            val,
            VirExpr::StructLit { .. }
                | VirExpr::StructUpdate { .. }
                | VirExpr::Int(_)
                | VirExpr::Bool(_)
                | VirExpr::Unit
                | VirExpr::Add(_, _)
                | VirExpr::Sub(_, _)
                | VirExpr::Mul(_, _)
                | VirExpr::TDiv(_, _)
                | VirExpr::TMod(_, _)
        ) {
            return VirExpr::ctor("Some", vec![val]);
        }
        val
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
                } else if s.ends_with("_i128") {
                    Some(Ty::Int128)
                } else if s.ends_with("_u128") {
                    Some(Ty::UInt128)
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
            ExprKind::Nil => Some(Ty::Option(Box::new(Ty::Unknown))),
            ExprKind::Ident(name) => {
                if let Some(t) = var_types.get(name) {
                    return Some(t.clone());
                }
                if name == "None" {
                    return Some(Ty::Option(Box::new(Ty::Unknown)));
                }
                if name == "Unit" {
                    return Some(Ty::Unit);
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
                if matches!(&base.kind, ExprKind::Ident(b) if b == "gpu")
                    && !var_types.contains_key("gpu")
                    && matches!(
                        field.as_str(),
                        "id" | "global_id"
                            | "global_id_x"
                            | "global_id_y"
                            | "global_id_z"
                            | "block_id"
                            | "block_id_x"
                            | "block_id_y"
                            | "block_id_z"
                            | "thread_id"
                            | "thread_id_x"
                            | "thread_id_y"
                            | "thread_id_z"
                            | "block_dim"
                            | "block_dim_x"
                            | "block_dim_y"
                            | "block_dim_z"
                            | "grid_dim"
                            | "grid_dim_x"
                            | "grid_dim_y"
                            | "grid_dim_z"
                            | "subgroup_size"
                            | "lane_id"
                    )
                {
                    return Some(Ty::Int64);
                }
                if let Some((_, (cty, _))) = self.resolve_module_const(base, field, None, Some(var_types)) {
                    return self.resolve_type_expr_to_ty(cty);
                }
                match field.as_str() {
                    "to_u128" => return Some(Ty::UInt128),
                    "to_i128" => return Some(Ty::Int128),
                    "to_u64" | "to_u64_exact" | "to_usize" | "to_size" | "size" | "len" => {
                        return Some(Ty::UInt64);
                    }
                    "to_u32" => return Some(Ty::UInt32),
                    "to_u16" => return Some(Ty::UInt16),
                    "to_u8" => return Some(Ty::UInt8),
                    "to_i64" | "to_i64_exact" | "to_int" => return Some(Ty::Int64),
                    "to_i32" => return Some(Ty::Int32),
                    "to_i16" => return Some(Ty::Int16),
                    "to_i8" => return Some(Ty::Int8),
                    "view" => return self.infer_expr_ty(base, var_types),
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
                    if let Some(owner) = ty_owner_name(&bty) {
                        if let Some(sig) = self
                            .checked
                            .methods
                            .get(&(owner, field.clone()))
                        {
                            return Some(sig.ret.clone());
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
            ExprKind::Index { base, .. } => {
                if let Some(bty) = self.infer_expr_ty(base, var_types) {
                    match bty.base_ty() {
                        Ty::Array(elem) | Ty::FixedArray(elem, _) | Ty::GpuSlice(elem) => {
                            return Some((**elem).clone())
                        }
                        Ty::Bytes | Ty::Str | Ty::String => return Some(Ty::UInt8),
                        _ => {}
                    }
                }
                None
            }
            ExprKind::Path { base, member } => {
                if let ExprKind::Ident(en) = &base.kind {
                    if !self.enums.contains_key(en) {
                        if matches!(member.as_str(), "MIN" | "MAX") {
                            match en.as_str() {
                                "Int128" | "I128" => return Some(Ty::Int128),
                                "UInt128" | "U128" => return Some(Ty::UInt128),
                                "Int64" | "I64" | "Int" | "ISize" => return Some(Ty::Int64),
                                "UInt64" | "U64" | "UInt" | "Size" | "USize" => {
                                    return Some(Ty::UInt64)
                                }
                                "Int32" | "I32" => return Some(Ty::Int32),
                                "UInt32" | "U32" => return Some(Ty::UInt32),
                                "Int16" | "I16" => return Some(Ty::Int16),
                                "UInt16" | "U16" => return Some(Ty::UInt16),
                                "Int8" | "I8" => return Some(Ty::Int8),
                                "UInt8" | "U8" | "Byte" => return Some(Ty::UInt8),
                                "Float64" | "F64" | "Float" => return Some(Ty::Float64),
                                "Float32" | "F32" => return Some(Ty::Float32),
                                _ => {}
                            }
                        } else if matches!(
                            member.as_str(),
                            "INFINITY" | "NEG_INFINITY" | "NAN" | "EPSILON"
                        ) {
                            match en.as_str() {
                                "Float64" | "F64" | "Float" => return Some(Ty::Float64),
                                "Float32" | "F32" => return Some(Ty::Float32),
                                _ => {}
                            }
                        }
                    }
                    if self.enums.contains_key(en) {
                        return Some(Ty::Enum(en.clone()));
                    }
                }
                None
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::Ident(name) = &callee.kind {
                    if name == "Some" {
                        let inner = args
                            .first()
                            .and_then(|a| self.infer_expr_ty(&a.value, var_types))
                            .unwrap_or(Ty::Unknown);
                        return Some(Ty::Option(Box::new(inner)));
                    }
                    if name == "Ok" || name == "Err" {
                        return Some(Ty::Result(Box::new(Ty::Unknown), Box::new(Ty::Unknown)));
                    }
                    if self.structs.contains_key(name) {
                        return Some(Ty::Struct {
                            name: name.clone(),
                            is_view: false,
                        });
                    }
                }
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "new" {
                        if let ExprKind::Ident(st) = &base.kind {
                            if self.structs.contains_key(st) {
                                return Some(Ty::Struct {
                                    name: st.clone(),
                                    is_view: false,
                                });
                            }
                        }
                    }
                    if let Some(owner) = self
                        .infer_expr_ty(base, var_types)
                        .and_then(|t| ty_owner_name(&t))
                    {
                        if let Some(sig) = self
                            .checked
                            .methods
                            .get(&(owner, field.clone()))
                        {
                            return Some(sig.ret.clone());
                        }
                    }
                }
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
            ExprKind::StructUpdate { base, .. } => self.infer_expr_ty(base, var_types),
            ExprKind::OrControl { expr, fallback } => {
                if let Some(t) = self.infer_expr_ty(expr, var_types) {
                    match t.base_ty() {
                        Ty::Option(inner) => return Some((**inner).clone()),
                        Ty::Result(ok, _) => return Some((**ok).clone()),
                        _ => {}
                    }
                }
                match fallback {
                    OrFallback::Expr(e) => self.infer_expr_ty(e, var_types),
                    OrFallback::Block(stmts) => self.infer_block_ty(stmts, var_types),
                    _ => None,
                }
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

    #[allow(clippy::type_complexity)]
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
        let mut fn_const_env = HashMap::new();
        let mut fn_var_type_exprs = HashMap::new();

        let mut const_generic_names: HashSet<String> = HashSet::new();
        for g in entry.impl_generics.iter().chain(f.generics.iter()) {
            if let GenericParam::Const { name, ty, .. } = g {
                const_generic_names.insert(name.clone());
                init_env.insert(name.clone(), VirExpr::Var(name.clone()));
                fn_const_env.insert(name.clone(), VirExpr::Var(name.clone()));
                let g_ty = self.resolve_type_expr_to_ty(ty).unwrap_or(Ty::UInt64);
                var_types.insert(name.clone(), g_ty);
            }
        }

        if let Some(owner_ty) = entry.owner_ty {
            let vty = self.vir_type(owner_ty);
            params.push(("self".to_string(), vty));
            let self_mut = f.name.ends_with('!')
                || body_mutates_field_ref(f.body.as_ref())
                || self.mutating_self_fns.contains(&entry.full_name);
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
            fn_var_type_exprs.insert("self".to_string(), owner_ty.clone());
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
                fn_var_type_exprs.insert(name.clone(), ty.clone());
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

        let prev_vte = std::mem::replace(
            &mut *self.current_var_type_exprs.borrow_mut(),
            fn_var_type_exprs,
        );
        let prev_cenv = std::mem::replace(
            &mut *self.current_const_env.borrow_mut(),
            fn_const_env,
        );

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

        let ret_is_optional = f
            .ret
            .as_ref()
            .map(|r| is_optional_type_expr(&r.ty))
            .unwrap_or(false);

        let pure_body = if include_pure_body && mut_params.is_empty() {
            f.body.as_ref().map(|b| {
                let wrap = |val: VirExpr,
                            ast_opt: Option<&Expr>,
                            _env: &HashMap<String, VirExpr>,
                            types: &HashMap<String, Ty>| {
                    if ret_is_optional {
                        self.maybe_wrap_optional(val, ast_opt, types)
                    } else {
                        val
                    }
                };
                self.lower_fn_body_cps(b, &init_env, &var_types, &wrap, &wrap)
            })
        } else {
            None
        };

        *self.current_var_type_exprs.borrow_mut() = prev_vte;
        *self.current_const_env.borrow_mut() = prev_cenv;

        // C10: Never expose unbound const-generic parameters (e.g. `N` in `Ring[N]`) in
        // `VirFnSummary.ensures` or `pure_body`, where callers of distinct instantiations
        // (`Ring[4]` vs `Ring[8]`) would conflate `N == N` or suffer capture by a local `N`.
        let requires: Vec<VirExpr> = if const_generic_names.is_empty() {
            requires
        } else {
            let mut cg_subst = HashMap::new();
            for cg in &const_generic_names {
                cg_subst.insert(cg.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("cg_{cg}"))));
            }
            requires.into_iter().map(|r| r.substitute(&cg_subst)).collect()
        };
        if !const_generic_names.is_empty() {
            ensures.retain(|e| !vir_expr_mentions_any(e, &const_generic_names));
        }
        let pure_body = pure_body.filter(|pb| {
            const_generic_names.is_empty() || !vir_expr_mentions_any(pb, &const_generic_names)
        });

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
        let mut fn_const_env = HashMap::new();
        let mut fn_var_type_exprs = HashMap::new();

        let mut mut_struct_params: Vec<(String, &TypeExpr)> = Vec::new();

        // Register const generic parameters (from `impl[const N: Size]` and function generics)
        for g in entry.impl_generics.iter().chain(f.generics.iter()) {
            if let GenericParam::Const { name, ty, .. } = g {
                if !init_env.contains_key(name) {
                    params.push((name.clone(), VirType::Int));
                    let var_expr = VirExpr::Var(name.clone());
                    init_env.insert(name.clone(), var_expr.clone());
                    fn_const_env.insert(name.clone(), var_expr.clone());
                    let g_ty = self.resolve_type_expr_to_ty(ty).unwrap_or(Ty::UInt64);
                    var_types.insert(name.clone(), g_ty);
                    hyps.extend(self.type_bounds_for(&var_expr, ty, &fn_const_env, &var_types));
                }
            }
        }

        if let Some(owner_ty) = entry.owner_ty {
            let vty = self.vir_type(owner_ty);
            params.push(("self".to_string(), vty));
            let self_mut = f.name.ends_with('!')
                || body_mutates_field_ref(f.body.as_ref())
                || self.mutating_self_fns.contains(&entry.full_name);
            if self_mut {
                mut_params.push("self".to_string());
                mut_struct_params.push(("self".to_string(), owner_ty));
            }
            let var_expr = VirExpr::Var("self".to_string());
            init_env.insert("self".to_string(), var_expr.clone());
            fn_var_type_exprs.insert("self".to_string(), owner_ty.clone());
            let st_ty = self
                .resolve_type_expr_to_ty(owner_ty)
                .unwrap_or(Ty::Unknown);
            var_types.insert("self".to_string(), st_ty);
            hyps.extend(self.type_bounds_for(&var_expr, owner_ty, &fn_const_env, &var_types));
        }

        for p in &f.params {
            if let Param::Regular { mode, name, ty, .. } = p {
                let vty = self.vir_type(ty);
                params.push((name.clone(), vty));
                if *mode == ParamMode::Mut {
                    mut_params.push(name.clone());
                    mut_struct_params.push((name.clone(), ty));
                }
                let var_expr = VirExpr::Var(name.clone());
                init_env.insert(name.clone(), var_expr.clone());
                fn_var_type_exprs.insert(name.clone(), ty.clone());
                let p_ty = self.resolve_type_expr_to_ty(ty).unwrap_or(Ty::Unknown);
                var_types.insert(name.clone(), p_ty);
                hyps.extend(self.type_bounds_for(&var_expr, ty, &fn_const_env, &var_types));
            }
        }

        if f.modifiers.is_gpu {
            let gpu_coords = [
                ("__gpu_id", true),
                ("__gpu_block_id_x", true),
                ("__gpu_thread_id_x", true),
                ("__gpu_block_dim_x", false),
                ("__gpu_grid_dim_x", false),
                ("__gpu_block_id_y", true),
                ("__gpu_thread_id_y", true),
                ("__gpu_block_dim_y", false),
                ("__gpu_grid_dim_y", false),
                ("__gpu_subgroup_size", false),
                ("__gpu_lane_id", true),
            ];
            for (cname, allow_zero) in gpu_coords {
                params.push((cname.to_string(), VirType::Int));
                let v = VirExpr::Var(cname.to_string());
                let lo = if allow_zero { 0 } else { 1 };
                hyps.push(VirExpr::ge(v.clone(), VirExpr::int(lo)));
                hyps.push(VirExpr::le(v, VirExpr::Int(i64_max())));
            }
            hyps.push(VirExpr::lt(
                VirExpr::Var("__gpu_thread_id_x".to_string()),
                VirExpr::Var("__gpu_block_dim_x".to_string()),
            ));
            hyps.push(VirExpr::lt(
                VirExpr::Var("__gpu_block_id_x".to_string()),
                VirExpr::Var("__gpu_grid_dim_x".to_string()),
            ));
            hyps.push(VirExpr::lt(
                VirExpr::Var("__gpu_lane_id".to_string()),
                VirExpr::Var("__gpu_subgroup_size".to_string()),
            ));
        }

        let prev_vte = std::mem::replace(
            &mut *self.current_var_type_exprs.borrow_mut(),
            fn_var_type_exprs,
        );
        let prev_cenv = std::mem::replace(
            &mut *self.current_const_env.borrow_mut(),
            fn_const_env.clone(),
        );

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

        // 2c. Loop invariant, loop decreases, and proof lemma obligations
        for (i, ex) in collector.extra.into_iter().enumerate() {
            let mut all_assumptions = hyps.clone();
            all_assumptions.extend(ex.guards);
            let mut ob_params = params.clone();
            ob_params.extend(ex.extra_params);
            out.push(VirObligation {
                name: format!("{fn_name}_{}_{i}", ex.name_suffix),
                fn_name: fn_name.clone(),
                kind: ex.kind,
                span: ex.span,
                params: ob_params,
                assumptions: all_assumptions,
                goal: ex.goal,
            });
        }

        // 3. Postcondition (`ensures`), struct invariant preservation, and refined return type obligations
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
        let ret_is_optional = f
            .ret
            .as_ref()
            .map(|r| is_optional_type_expr(&r.ty))
            .unwrap_or(false);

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

        // Collect direct AND nested struct invariants that must be preserved by mutating methods / functions
        let mut param_inv_targets: Vec<(String, StructInvTarget<'_>)> = Vec::new();
        for (pname, pty) in &mut_struct_params {
            let mut targets = Vec::new();
            self.collect_struct_inv_targets(
                pty,
                &fn_const_env,
                &var_types,
                &mut Vec::new(),
                &mut HashSet::new(),
                &mut targets,
            );
            for t in targets {
                param_inv_targets.push((pname.clone(), t));
            }
        }
        let mut ret_inv_targets: Vec<StructInvTarget<'_>> = Vec::new();
        if let Some(r) = f.ret.as_ref() {
            self.collect_struct_inv_targets(
                &r.ty,
                &fn_const_env,
                &var_types,
                &mut Vec::new(),
                &mut HashSet::new(),
                &mut ret_inv_targets,
            );
        }

        if !ensures_clauses.is_empty()
            || !ret_refinement_preds.is_empty()
            || !param_inv_targets.is_empty()
            || !ret_inv_targets.is_empty()
        {
            let body = f.body.as_ref().unwrap();
            let mut_set: HashSet<String> = mut_params.iter().cloned().collect();
            let prev_bool_cps = self.in_bool_obligation_cps.replace(true);

            for (ei, c) in ensures_clauses.iter().enumerate() {
                let eval_ensures = |ret_val: VirExpr,
                                    ast_opt: Option<&Expr>,
                                    post_env: &HashMap<String, VirExpr>,
                                    post_types: &HashMap<String, Ty>| {
                    let wrapped_ret = if ret_is_optional {
                        self.maybe_wrap_optional(ret_val, ast_opt, post_types)
                    } else {
                        ret_val
                    };
                    let mut ensures_env = init_env.clone();
                    for mp in &mut_set {
                        if let Some(v) = post_env.get(mp) {
                            ensures_env.insert(mp.clone(), v.clone());
                        }
                    }
                    ensures_env.insert(ret_binding.clone(), wrapped_ret);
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
                let eval_ret_ref = |ret_val: VirExpr,
                                    ast_opt: Option<&Expr>,
                                    _post_env: &HashMap<String, VirExpr>,
                                    post_types: &HashMap<String, Ty>| {
                    let wrapped_ret = if ret_is_optional {
                        self.maybe_wrap_optional(ret_val, ast_opt, post_types)
                    } else {
                        ret_val
                    };
                    let mut subst = HashMap::new();
                    subst.insert(ret_binding.clone(), wrapped_ret);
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

            // Struct invariant preservation for mutated `self` and `mut` struct params (including nested structs!)
            let mut inv_idx = 0usize;
            for (pname, target) in &param_inv_targets {
                let eval_inv = |_ret_val: VirExpr,
                                _ast_opt: Option<&Expr>,
                                post_env: &HashMap<String, VirExpr>,
                                _post_types: &HashMap<String, Ty>| {
                    let mut cur_val = post_env
                        .get(pname)
                        .cloned()
                        .unwrap_or_else(|| VirExpr::Var(pname.clone()));
                    for fld in &target.field_path {
                        cur_val = VirExpr::Field {
                            base: Box::new(cur_val),
                            field: fld.clone(),
                        };
                    }
                    let mut inv_env = target.const_env.clone();
                    inv_env.insert("self".to_string(), cur_val.clone());
                    let mut inv_types = var_types.clone();
                    inv_types.extend(target.const_types.clone());
                    inv_types.insert(
                        "self".to_string(),
                        Ty::Struct {
                            name: target.struct_name.clone(),
                            is_view: target.is_view,
                        },
                    );
                    let saved_vte = self.current_var_type_exprs.borrow().clone();
                    let saved_cenv = self.current_const_env.borrow().clone();
                    self.current_var_type_exprs
                        .borrow_mut()
                        .insert("self".to_string(), target.struct_ty.clone());
                    *self.current_const_env.borrow_mut() = target.outer_const_env.clone();
                    let res = self.lower_expr_internal(
                        target.inv_expr,
                        Some(&cur_val),
                        &inv_env,
                        &inv_types,
                    );
                    *self.current_var_type_exprs.borrow_mut() = saved_vte;
                    *self.current_const_env.borrow_mut() = saved_cenv;
                    res
                };
                let goal = self.lower_fn_body_cps(
                    body,
                    &init_env,
                    &var_types,
                    &eval_inv,
                    &eval_inv,
                );
                out.push(VirObligation {
                    name: format!("{fn_name}_struct_inv_{inv_idx}"),
                    fn_name: fn_name.clone(),
                    kind: ObligationKind::StructInvariant {
                        struct_name: target.struct_name.clone(),
                    },
                    span: target.inv_expr.span,
                    params: params.clone(),
                    assumptions: hyps.clone(),
                    goal,
                });
                inv_idx += 1;
            }

            // Struct invariant check on returned struct value (including nested structs!)
            for target in &ret_inv_targets {
                let eval_ret_inv = |ret_val: VirExpr,
                                    _ast_opt: Option<&Expr>,
                                    _post_env: &HashMap<String, VirExpr>,
                                    _post_types: &HashMap<String, Ty>| {
                    let mut cur_val = ret_val;
                    for fld in &target.field_path {
                        cur_val = VirExpr::Field {
                            base: Box::new(cur_val),
                            field: fld.clone(),
                        };
                    }
                    let mut inv_env = target.const_env.clone();
                    inv_env.insert("self".to_string(), cur_val.clone());
                    let mut inv_types = var_types.clone();
                    inv_types.extend(target.const_types.clone());
                    inv_types.insert(
                        "self".to_string(),
                        Ty::Struct {
                            name: target.struct_name.clone(),
                            is_view: target.is_view,
                        },
                    );
                    let saved_vte = self.current_var_type_exprs.borrow().clone();
                    let saved_cenv = self.current_const_env.borrow().clone();
                    self.current_var_type_exprs
                        .borrow_mut()
                        .insert("self".to_string(), target.struct_ty.clone());
                    *self.current_const_env.borrow_mut() = target.outer_const_env.clone();
                    let res = self.lower_expr_internal(
                        target.inv_expr,
                        Some(&cur_val),
                        &inv_env,
                        &inv_types,
                    );
                    *self.current_var_type_exprs.borrow_mut() = saved_vte;
                    *self.current_const_env.borrow_mut() = saved_cenv;
                    res
                };
                let goal = self.lower_fn_body_cps(
                    body,
                    &init_env,
                    &var_types,
                    &eval_ret_inv,
                    &eval_ret_inv,
                );
                out.push(VirObligation {
                    name: format!("{fn_name}_ret_struct_inv_{inv_idx}"),
                    fn_name: fn_name.clone(),
                    kind: ObligationKind::StructInvariant {
                        struct_name: target.struct_name.clone(),
                    },
                    span: ret_span,
                    params: params.clone(),
                    assumptions: hyps.clone(),
                    goal,
                });
                inv_idx += 1;
            }
            self.in_bool_obligation_cps.set(prev_bool_cps);
        }

        *self.current_var_type_exprs.borrow_mut() = prev_vte;
        *self.current_const_env.borrow_mut() = prev_cenv;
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
                    attrs: Vec::new(),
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
                    None,
                )
            }
            FnBody::Block(stmts) => self.lower_stmts_cps(
                stmts,
                init_env,
                var_types,
                &VirExpr::Unit,
                on_return,
                on_fallthrough,
                None,
            ),
        }
    }

    fn wrap_inv_guards(pre_invs: Vec<VirExpr>, post_invs: Vec<VirExpr>, cont: VirExpr) -> VirExpr {
        let cont = match post_invs.into_iter().reduce(VirExpr::and) {
            Some(post) => VirExpr::implies(post, cont),
            None => cont,
        };
        match pre_invs.into_iter().reduce(VirExpr::and) {
            Some(pre) => VirExpr::and(pre, cont),
            None => cont,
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

    #[allow(clippy::too_many_arguments)]
    fn lower_stmts_cps(
        &self,
        stmts: &[Stmt],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
    ) -> VirExpr {
        let Some((first, rest)) = stmts.split_first() else {
            return on_fallthrough(default_val.clone(), None, env, var_types);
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
                    loop_kont,
                    &|val, _, after_env, _| {
                        self.bind_ssa(name, val, after_env, |bound_env| {
                            self.lower_stmts_cps(
                                rest,
                                bound_env,
                                &next_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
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
                    loop_kont,
                    &|rhs, _, after_env, _| {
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
                            loop_kont,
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
                        loop_kont,
                        &|v, ast_opt, e2, t2| on_return(v, ast_opt, e2, t2),
                    ),
                    None => on_return(default_val.clone(), None, ret_env, var_types),
                };
                match guard {
                    None => emit_ret(env),
                    Some(PostfixGuard::If(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let then_v = emit_ret(post_cond_env);
                            let else_v = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(c, then_v, else_v)
                        },
                    ),
                    Some(PostfixGuard::Unless(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let then_v = emit_ret(post_cond_env);
                            let else_v = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(VirExpr::not(c), then_v, else_v)
                        },
                    ),
                }
            }
            StmtKind::Expr(e) => {
                if is_last {
                    self.lower_value_then(
                        e,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        on_fallthrough,
                    )
                } else {
                    self.lower_stmt_expr_nonlast(
                        e,
                        rest,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    )
                }
            }
            StmtKind::While {
                cond,
                contracts,
                body,
            } => {
                let invariants: Vec<&Expr> = contracts
                    .iter()
                    .filter(|c| matches!(c.kind, ContractKind::Invariant))
                    .map(|c| &c.expr)
                    .collect();

                if !invariants.is_empty() {
                    let mut iter_mod = HashSet::new();
                    let mut break_mod = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        cond,
                        Some(&self.mutating_self_fns),
                        &mut iter_mod,
                    );
                    let (_, body_has_break) = collect_backedge_modified_vars_with_muts(
                        body,
                        Some(&self.mutating_self_fns),
                        &self.consts,
                        &mut iter_mod,
                        &mut break_mod,
                    );
                    let (cond_has_break, _) = expr_scan_loop_ctrl(cond);
                    let has_break = body_has_break || cond_has_break;

                    // Build normal-exit environment and post-loop assumptions
                    let (exit_env, exit_hyps) = if !has_break {
                        let mut e_env = env.clone();
                        let mut hyps = Vec::new();
                        let mut sorted_mod: Vec<String> = iter_mod.iter().cloned().collect();
                        sorted_mod.sort();
                        for v in &sorted_mod {
                            let fresh = VirExpr::Var(self.fresh_tmp(&format!("exit_{v}")));
                            if let Some(ty) = var_types.get(v) {
                                if let Some(b) = Self::int_bounds_for_ty(ty.base_ty(), &fresh) {
                                    hyps.push(b);
                                }
                            }
                            e_env.insert(v.clone(), fresh);
                        }
                        for inv in &invariants {
                            hyps.push(self.lower_expr_internal(inv, None, &e_env, var_types));
                        }
                        let cond_exit = self.lower_expr_internal(cond, None, &e_env, var_types);
                        hyps.push(VirExpr::not(cond_exit));
                        self.havoc_mut_calls_in_expr(cond, &mut e_env);
                        (e_env, hyps)
                    } else {
                        let mut all_mod = HashSet::new();
                        collect_modified_vars_in_expr_with_muts(
                            cond,
                            Some(&self.mutating_self_fns),
                            &mut all_mod,
                        );
                        collect_modified_vars_in_stmts_with_muts(
                            body,
                            Some(&self.mutating_self_fns),
                            &mut all_mod,
                        );
                        let mut e_env = env.clone();
                        for v in &all_mod {
                            e_env.insert(
                                v.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))),
                            );
                        }
                        (e_env, Vec::new())
                    };

                    let cont = self.lower_stmts_cps(
                        rest,
                        &exit_env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    );
                    let normal_exit = match exit_hyps.into_iter().reduce(VirExpr::and) {
                        Some(h) => VirExpr::implies(h, cont),
                        None => cont,
                    };

                    if stmts_can_return(body) || expr_can_return(cond) {
                        let mut head_env = env.clone();
                        let mut head_hyps = Vec::new();
                        let mut sorted_mod: Vec<String> = iter_mod.iter().cloned().collect();
                        sorted_mod.sort();
                        for v in &sorted_mod {
                            let fresh = VirExpr::Var(self.fresh_tmp(&format!("iter_{v}")));
                            if let Some(ty) = var_types.get(v) {
                                if let Some(b) = Self::int_bounds_for_ty(ty.base_ty(), &fresh) {
                                    head_hyps.push(b);
                                }
                            }
                            head_env.insert(v.clone(), fresh);
                        }
                        for inv in &invariants {
                            head_hyps.push(self.lower_expr_internal(inv, None, &head_env, var_types));
                        }
                        let noop_cont = |_: VirExpr,
                                         _: Option<&Expr>,
                                         _: &HashMap<String, VirExpr>,
                                         _: &HashMap<String, Ty>| {
                            VirExpr::Bool(true)
                        };
                        let inner_lk = LoopKont {
                            on_break: &noop_cont,
                            on_next: &noop_cont,
                        };
                        let cond_and_body = if expr_can_return(cond) {
                            self.lower_value_then(
                                cond,
                                &head_env,
                                var_types,
                                default_val,
                                on_return,
                                Some(&inner_lk),
                                &|c_val, _, after_cond_env, after_cond_types| {
                                    let body_ret_goal = self.lower_stmts_cps(
                                        body,
                                        after_cond_env,
                                        after_cond_types,
                                        default_val,
                                        on_return,
                                        &noop_cont,
                                        Some(&inner_lk),
                                    );
                                    VirExpr::implies(c_val, body_ret_goal)
                                },
                            )
                        } else {
                            let cond_head =
                                self.lower_expr_internal(cond, None, &head_env, var_types);
                            let mut after_cond_env = head_env.clone();
                            self.havoc_mut_calls_in_expr(cond, &mut after_cond_env);
                            let body_ret_goal = self.lower_stmts_cps(
                                body,
                                &after_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                &noop_cont,
                                Some(&inner_lk),
                            );
                            VirExpr::implies(cond_head, body_ret_goal)
                        };
                        let early_ret = match head_hyps.into_iter().reduce(VirExpr::and) {
                            Some(h) => VirExpr::implies(h, cond_and_body),
                            None => cond_and_body,
                        };
                        VirExpr::and(early_ret, normal_exit)
                    } else {
                        normal_exit
                    }
                } else {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        cond,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    collect_modified_vars_in_stmts_with_muts(
                        body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    let mut next_env = env.clone();
                    for v in &modified {
                        next_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))),
                        );
                    }
                    let cont = self.lower_stmts_cps(
                        rest,
                        &next_env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    );
                    if stmts_can_return(body) || expr_can_return(cond) {
                        let ret_val = VirExpr::Opaque(self.fresh_tmp("loop_ret"));
                        VirExpr::ite(
                            self.opaque_bool("while_ret"),
                            on_return(ret_val, None, &next_env, var_types),
                            cont,
                        )
                    } else {
                        cont
                    }
                }
            }
            StmtKind::For { iter, body, .. } => {
                let mut modified = HashSet::new();
                collect_modified_vars_in_expr_with_muts(
                    iter,
                    Some(&self.mutating_self_fns),
                    &mut modified,
                );
                collect_modified_vars_in_stmts_with_muts(
                    body,
                    Some(&self.mutating_self_fns),
                    &mut modified,
                );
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
                    loop_kont,
                );
                if stmts_can_return(body) || expr_can_return(iter) {
                    let ret_val = VirExpr::Opaque(self.fresh_tmp("for_ret"));
                    VirExpr::ite(
                        self.opaque_bool("for_ret"),
                        on_return(ret_val, None, &next_env, var_types),
                        cont,
                    )
                } else {
                    cont
                }
            }
            StmtKind::Defer(body) => {
                let mut modified = HashSet::new();
                collect_modified_vars_in_stmts_with_muts(
                    body,
                    Some(&self.mutating_self_fns),
                    &mut modified,
                );
                if modified.is_empty() {
                    self.lower_stmts_cps(
                        rest,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    )
                } else {
                    let wrapped_ret = |val: VirExpr,
                                       ast_opt: Option<&Expr>,
                                       post_env: &HashMap<String, VirExpr>,
                                       post_types: &HashMap<String, Ty>| {
                        let mut e2 = post_env.clone();
                        for v in &modified {
                            e2.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))));
                        }
                        on_return(val, ast_opt, &e2, post_types)
                    };
                    let wrapped_fall = |val: VirExpr,
                                        ast_opt: Option<&Expr>,
                                        post_env: &HashMap<String, VirExpr>,
                                        post_types: &HashMap<String, Ty>| {
                        let mut e2 = post_env.clone();
                        for v in &modified {
                            e2.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))));
                        }
                        on_fallthrough(val, ast_opt, &e2, post_types)
                    };
                    if let Some(lk) = loop_kont {
                        let wrapped_brk = |val: VirExpr,
                                           ast_opt: Option<&Expr>,
                                           post_env: &HashMap<String, VirExpr>,
                                           post_types: &HashMap<String, Ty>| {
                            let mut e2 = post_env.clone();
                            for v in &modified {
                                e2.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))));
                            }
                            (lk.on_break)(val, ast_opt, &e2, post_types)
                        };
                        let wrapped_nxt = |val: VirExpr,
                                           ast_opt: Option<&Expr>,
                                           post_env: &HashMap<String, VirExpr>,
                                           post_types: &HashMap<String, Ty>| {
                            let mut e2 = post_env.clone();
                            for v in &modified {
                                e2.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))));
                            }
                            (lk.on_next)(val, ast_opt, &e2, post_types)
                        };
                        let wrapped_lk = LoopKont {
                            on_break: &wrapped_brk,
                            on_next: &wrapped_nxt,
                        };
                        self.lower_stmts_cps(
                            rest,
                            env,
                            var_types,
                            default_val,
                            &wrapped_ret,
                            &wrapped_fall,
                            Some(&wrapped_lk),
                        )
                    } else {
                        self.lower_stmts_cps(
                            rest,
                            env,
                            var_types,
                            default_val,
                            &wrapped_ret,
                            &wrapped_fall,
                            None,
                        )
                    }
                }
            }
            StmtKind::Break { guard } => {
                let brk_cont = loop_kont.map(|lk| lk.on_break).unwrap_or(on_fallthrough);
                match guard {
                    None => brk_cont(default_val.clone(), None, env, var_types),
                    Some(PostfixGuard::If(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let brk = brk_cont(default_val.clone(), None, post_cond_env, var_types);
                            let cont = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(c, brk, cont)
                        },
                    ),
                    Some(PostfixGuard::Unless(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let brk = brk_cont(default_val.clone(), None, post_cond_env, var_types);
                            let cont = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(VirExpr::not(c), brk, cont)
                        },
                    ),
                }
            }
            StmtKind::Next { guard } => {
                let nxt_cont = loop_kont.map(|lk| lk.on_next).unwrap_or(on_fallthrough);
                match guard {
                    None => nxt_cont(default_val.clone(), None, env, var_types),
                    Some(PostfixGuard::If(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let nxt = nxt_cont(default_val.clone(), None, post_cond_env, var_types);
                            let cont = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(c, nxt, cont)
                        },
                    ),
                    Some(PostfixGuard::Unless(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let nxt = nxt_cont(default_val.clone(), None, post_cond_env, var_types);
                            let cont = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(VirExpr::not(c), nxt, cont)
                        },
                    ),
                }
            }
            StmtKind::Proof(_) => self.lower_stmts_cps(
                rest,
                env,
                var_types,
                default_val,
                on_return,
                on_fallthrough,
                loop_kont,
            ),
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
        loop_kont: Option<&LoopKont<'_>>,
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
                let any_loop_ctrl = loop_kont.is_some()
                    && (if_cond_can_loop_ctrl(cond)
                        || stmts_can_loop_ctrl(then_branch)
                        || elsifs
                            .iter()
                            .any(|(c, b)| if_cond_can_loop_ctrl(c) || stmts_can_loop_ctrl(b))
                        || else_branch
                            .as_deref()
                            .map(stmts_can_loop_ctrl)
                            .unwrap_or(false));

                if !any_ret && !any_loop_ctrl {
                    // Merge modified variables across branches with Ite so `rest` is lowered ONCE!
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_if_with_muts(
                        cond,
                        then_branch,
                        elsifs,
                        else_branch.as_deref(),
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    if modified.is_empty() {
                        return self.lower_stmts_cps(
                            rest,
                            env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                            loop_kont,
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
                                loop_kont,
                            )
                        },
                    );
                }

                // Some branch may return, break, or next: use CPS so control-flow exits jump directly
                // while falling-through branches proceed to `rest`.
                self.lower_if_cps(
                    cond,
                    then_branch,
                    elsifs,
                    else_branch.as_deref(),
                    env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    &|_, _, after_env, after_types| {
                        self.lower_stmts_cps(
                            rest,
                            after_env,
                            after_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                            loop_kont,
                        )
                    },
                )
            }
            ExprKind::Match { scrutinee, arms } => {
                let any_ret = expr_can_return(scrutinee)
                    || arms.iter().any(|arm| stmts_can_return(&arm.body));
                let any_loop_ctrl = loop_kont.is_some()
                    && (expr_can_loop_ctrl(scrutinee)
                        || arms.iter().any(|arm| stmts_can_loop_ctrl(&arm.body)));
                if !any_ret && !any_loop_ctrl {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        scrutinee,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    for arm in arms {
                        collect_modified_vars_in_stmts_with_muts(
                            &arm.body,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        );
                    }
                    if modified.is_empty() {
                        return self.lower_stmts_cps(
                            rest,
                            env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                            loop_kont,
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
                    loop_kont,
                    &|_, _, after_env, after_types| {
                        self.lower_stmts_cps(
                            rest,
                            after_env,
                            after_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                            loop_kont,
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
                loop_kont,
                &|_, _, after_env, after_types| {
                    self.lower_stmts_cps(
                        rest,
                        after_env,
                        after_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    )
                },
            ),
            _ => {
                let (next_env, pre_invs, post_invs) =
                    self.havoc_mut_calls_with_invs(e, env, var_types);
                let mut cont = self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
                );
                if expr_can_return(e) {
                    cont = VirExpr::ite(
                        self.opaque_bool("expr_ret"),
                        on_return(
                            VirExpr::Opaque(self.fresh_tmp("expr_ret_val")),
                            None,
                            &next_env,
                            var_types,
                        ),
                        cont,
                    );
                }
                if let Some(lk) = loop_kont {
                    let (e_brk, e_nxt) = expr_scan_loop_ctrl(e);
                    if e_brk {
                        cont = VirExpr::ite(
                            self.opaque_bool("expr_brk"),
                            (lk.on_break)(default_val.clone(), None, &next_env, var_types),
                            cont,
                        );
                    }
                    if e_nxt {
                        cont = VirExpr::ite(
                            self.opaque_bool("expr_nxt"),
                            (lk.on_next)(default_val.clone(), None, &next_env, var_types),
                            cont,
                        );
                    }
                }
                Self::wrap_inv_guards(pre_invs, post_invs, cont)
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
        let mut else_init_env = env.clone();
        match cond {
            IfCond::Expr(e) => self.havoc_mut_calls_in_expr(e, &mut else_init_env),
            IfCond::Binding { value, .. } => {
                self.havoc_mut_calls_in_expr(value, &mut else_init_env);
            }
        }
        let then_env = self.eval_nonreturning_block_env(then_branch, &then_init_env, var_types);
        let else_env = if let Some(((next_cond, next_then), rest)) = elsifs.split_first() {
            self.merge_if_envs(
                next_cond,
                next_then,
                rest,
                else_branch,
                &else_init_env,
                var_types,
                modified,
            )
        } else if let Some(eb) = else_branch {
            self.eval_nonreturning_block_env(eb, &else_init_env, var_types)
        } else {
            else_init_env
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
                    collect_modified_vars_in_if_with_muts(
                        cond,
                        then_branch,
                        elsifs,
                        else_branch.as_deref(),
                        Some(&self.mutating_self_fns),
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
                    collect_modified_vars_in_expr_with_muts(
                        cond,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    collect_modified_vars_in_stmts_with_muts(
                        body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    for v in modified {
                        cur_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))));
                    }
                }
                StmtKind::For { iter, body, .. } => {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        iter,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    collect_modified_vars_in_stmts_with_muts(
                        body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    for v in modified {
                        cur_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))));
                    }
                }
                StmtKind::Expr(e) => {
                    self.havoc_mut_calls_in_expr(e, &mut cur_env);
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        e,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    for v in modified {
                        cur_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("mut_{v}"))));
                    }
                }
                StmtKind::Defer(body) => {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_stmts_with_muts(
                        body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    for v in modified {
                        cur_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))),
                        );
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

    #[allow(clippy::too_many_arguments)]
    fn lower_value_then(
        &self,
        expr: &Expr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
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
                loop_kont,
                on_val,
            ),
            ExprKind::Match { scrutinee, arms } => self.lower_match_cps(
                scrutinee,
                arms,
                env,
                var_types,
                default_val,
                on_return,
                loop_kont,
                on_val,
            ),
            ExprKind::OrControl {
                expr: inner,
                fallback,
            } => {
                let (ok_cond, ok_val) = self.lower_or_control_probe(inner, env, var_types);
                let mut after_env = env.clone();
                self.havoc_mut_calls_in_expr(inner, &mut after_env);
                let then_v = on_val(ok_val, None, &after_env, var_types);
                let else_v = match fallback {
                    OrFallback::Return(opt_e) => match opt_e {
                        Some(re) => self.lower_value_then(
                            re,
                            &after_env,
                            var_types,
                            default_val,
                            on_return,
                            loop_kont,
                            &|v, ast_opt, e2, t2| on_return(v, ast_opt, e2, t2),
                        ),
                        None => on_return(default_val.clone(), None, &after_env, var_types),
                    },
                    OrFallback::Expr(fe) => self.lower_value_then(
                        fe,
                        &after_env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        on_val,
                    ),
                    OrFallback::Block(stmts) => self.lower_stmts_cps(
                        stmts,
                        &after_env,
                        var_types,
                        default_val,
                        on_return,
                        on_val,
                        loop_kont,
                    ),
                    OrFallback::Break => {
                        if let Some(lk) = loop_kont {
                            (lk.on_break)(default_val.clone(), None, &after_env, var_types)
                        } else {
                            on_val(
                                VirExpr::Opaque(self.fresh_tmp("or_brk")),
                                None,
                                &after_env,
                                var_types,
                            )
                        }
                    }
                    OrFallback::Next => {
                        if let Some(lk) = loop_kont {
                            (lk.on_next)(default_val.clone(), None, &after_env, var_types)
                        } else {
                            on_val(
                                VirExpr::Opaque(self.fresh_tmp("or_nxt")),
                                None,
                                &after_env,
                                var_types,
                            )
                        }
                    }
                };
                VirExpr::ite(ok_cond, then_v, else_v)
            }
            _ => {
                let v = self.lower_expr_internal(expr, None, env, var_types);
                let (next_env, pre_invs, post_invs) =
                    self.havoc_mut_calls_with_invs(expr, env, var_types);
                let mut res = on_val(v, Some(expr), &next_env, var_types);
                if expr_can_return(expr) {
                    res = VirExpr::ite(
                        self.opaque_bool("sub_ret"),
                        on_return(
                            VirExpr::Opaque(self.fresh_tmp("sub_ret_val")),
                            None,
                            &next_env,
                            var_types,
                        ),
                        res,
                    );
                }
                if let Some(lk) = loop_kont {
                    let (e_brk, e_nxt) = expr_scan_loop_ctrl(expr);
                    if e_brk {
                        res = VirExpr::ite(
                            self.opaque_bool("sub_brk"),
                            (lk.on_break)(default_val.clone(), None, &next_env, var_types),
                            res,
                        );
                    }
                    if e_nxt {
                        res = VirExpr::ite(
                            self.opaque_bool("sub_nxt"),
                            (lk.on_next)(default_val.clone(), None, &next_env, var_types),
                            res,
                        );
                    }
                }
                Self::wrap_inv_guards(pre_invs, post_invs, res)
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
        loop_kont: Option<&LoopKont<'_>>,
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
                        loop_kont,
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
                    loop_kont,
                )
            }
            AssignTarget::Expr(lhs @ Expr {
                kind: ExprKind::FieldAccess { .. } | ExprKind::Index { .. },
                ..
            }) => {
                if let Some((root_name, steps)) = extract_lvalue_path(lhs) {
                    return self.lower_lvalue_indices_then(
                        &steps,
                        Vec::new(),
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|resolved_steps, after_env| {
                            let mut next_env = after_env.clone();
                            let cur_root = next_env
                                .get(&root_name)
                                .cloned()
                                .unwrap_or_else(|| VirExpr::Var(root_name.clone()));
                            let updated = self.update_nested_lvalue_resolved(
                                &cur_root,
                                resolved_steps,
                                op,
                                rhs.clone(),
                            );
                            next_env.insert(root_name.clone(), updated);
                            self.lower_stmts_cps(
                                rest,
                                &next_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            )
                        },
                    );
                }
                let mut next_env = env.clone();
                if let Some(root_name) = extract_root_ident(lhs) {
                    next_env.insert(
                        root_name.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("lval_mut_{root_name}"))),
                    );
                }
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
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
                        loop_kont,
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
                        loop_kont,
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
                                loop_kont,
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
                    loop_kont,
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
                        for (t, v) in targets.iter().zip(vals) {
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
                            loop_kont,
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
                    loop_kont,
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
                    loop_kont,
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
                kind: ExprKind::FieldAccess { .. } | ExprKind::Index { .. },
                ..
            }) => {
                if let Some((root_name, steps)) = extract_lvalue_path(lhs) {
                    let cur_root = env
                        .get(&root_name)
                        .cloned()
                        .unwrap_or_else(|| VirExpr::Var(root_name.clone()));
                    let updated =
                        self.update_nested_lvalue(&cur_root, &steps, op, rhs, env, var_types);
                    env.insert(root_name, updated);
                } else if let Some(root_name) = extract_root_ident(lhs) {
                    env.insert(
                        root_name.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("lval_mut_{root_name}"))),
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
                        for (n, v) in names.iter().zip(vals) {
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
                        for (t, v) in targets.iter().zip(vals) {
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

    fn update_nested_lvalue(
        &self,
        cur: &VirExpr,
        steps: &[LValueStep<'_>],
        op: AssignOp,
        rhs: VirExpr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> VirExpr {
        debug_assert!(!steps.is_empty());
        match &steps[0] {
            LValueStep::Field(field) => {
                let cur_field = VirExpr::Field {
                    base: Box::new(cur.clone()),
                    field: field.clone(),
                };
                let new_field = if steps.len() == 1 {
                    self.apply_assign_op(op, cur_field, rhs)
                } else {
                    self.update_nested_lvalue(&cur_field, &steps[1..], op, rhs, env, var_types)
                };
                VirExpr::StructUpdate {
                    base: Box::new(cur.clone()),
                    updates: vec![(field.clone(), new_field)],
                }
            }
            LValueStep::Index(idx_ast) => {
                let idx_vir = self.lower_expr_internal(idx_ast, None, env, var_types);
                let cur_elem = VirExpr::select(cur.clone(), idx_vir.clone());
                let new_elem = if steps.len() == 1 {
                    self.apply_assign_op(op, cur_elem, rhs)
                } else {
                    self.update_nested_lvalue(&cur_elem, &steps[1..], op, rhs, env, var_types)
                };
                VirExpr::store(cur.clone(), idx_vir, new_elem)
            }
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

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn lower_lvalue_indices_then(
        &self,
        steps: &[LValueStep<'_>],
        mut acc: Vec<ResolvedLValueStep>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
        cont: &dyn Fn(&[ResolvedLValueStep], &HashMap<String, VirExpr>) -> VirExpr,
    ) -> VirExpr {
        let Some((first, rest)) = steps.split_first() else {
            return cont(&acc, env);
        };
        match first {
            LValueStep::Field(f) => {
                acc.push(ResolvedLValueStep::Field(f.clone()));
                self.lower_lvalue_indices_then(
                    rest,
                    acc,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    cont,
                )
            }
            LValueStep::Index(idx_ast) => {
                if expr_can_return(idx_ast)
                    || (loop_kont.is_some() && expr_can_loop_ctrl(idx_ast))
                {
                    self.lower_value_then(
                        idx_ast,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|idx_v, _, after_env, _| {
                            let mut next_acc = acc.clone();
                            next_acc.push(ResolvedLValueStep::Index(idx_v));
                            self.lower_lvalue_indices_then(
                                rest,
                                next_acc,
                                after_env,
                                var_types,
                                default_val,
                                on_return,
                                loop_kont,
                                cont,
                            )
                        },
                    )
                } else {
                    let idx_v = self.lower_expr_internal(idx_ast, None, env, var_types);
                    let mut after_env = env.clone();
                    self.havoc_mut_calls_in_expr(idx_ast, &mut after_env);
                    acc.push(ResolvedLValueStep::Index(idx_v));
                    self.lower_lvalue_indices_then(
                        rest,
                        acc,
                        &after_env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        cont,
                    )
                }
            }
        }
    }

    fn update_nested_lvalue_resolved(
        &self,
        cur: &VirExpr,
        steps: &[ResolvedLValueStep],
        op: AssignOp,
        rhs: VirExpr,
    ) -> VirExpr {
        debug_assert!(!steps.is_empty());
        match &steps[0] {
            ResolvedLValueStep::Field(field) => {
                let cur_field = VirExpr::Field {
                    base: Box::new(cur.clone()),
                    field: field.clone(),
                };
                let new_field = if steps.len() == 1 {
                    self.apply_assign_op(op, cur_field, rhs)
                } else {
                    self.update_nested_lvalue_resolved(&cur_field, &steps[1..], op, rhs)
                };
                VirExpr::StructUpdate {
                    base: Box::new(cur.clone()),
                    updates: vec![(field.clone(), new_field)],
                }
            }
            ResolvedLValueStep::Index(idx_vir) => {
                let cur_elem = VirExpr::select(cur.clone(), idx_vir.clone());
                let new_elem = if steps.len() == 1 {
                    self.apply_assign_op(op, cur_elem, rhs)
                } else {
                    self.update_nested_lvalue_resolved(&cur_elem, &steps[1..], op, rhs)
                };
                VirExpr::store(cur.clone(), idx_vir.clone(), new_elem)
            }
        }
    }

    fn collect_all_callees_in_body(
        &self,
        body: &FnBody,
        owner_ty: Option<&TypeExpr>,
        out: &mut Vec<(String, Span)>,
    ) {
        let mut var_types = HashMap::new();
        if let Some(ot) = owner_ty {
            if let Some(ty) = self.resolve_type_expr_to_ty(ot) {
                var_types.insert("self".to_string(), ty);
            }
        }
        match body {
            FnBody::Expr(e) => self.collect_all_callees_in_expr(e, &var_types, out),
            FnBody::Block(stmts) => self.collect_all_callees_in_stmts(stmts, &var_types, out),
        }
    }

    fn collect_all_callees_in_stmts(
        &self,
        stmts: &[Stmt],
        var_types: &HashMap<String, Ty>,
        out: &mut Vec<(String, Span)>,
    ) {
        for s in stmts {
            match &s.kind {
                StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
                    self.collect_all_callees_in_expr(e, var_types, out);
                }
                StmtKind::Assign { target, value, .. } => {
                    if let AssignTarget::Expr(lhs) = target {
                        self.collect_all_callees_in_expr(lhs, var_types, out);
                    } else if let AssignTarget::Multi(targets) = target {
                        for t in targets {
                            self.collect_all_callees_in_expr(t, var_types, out);
                        }
                    }
                    self.collect_all_callees_in_expr(value, var_types, out);
                }
                StmtKind::Return { value, guard } => {
                    if let Some(e) = value {
                        self.collect_all_callees_in_expr(e, var_types, out);
                    }
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        self.collect_all_callees_in_expr(c, var_types, out);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        self.collect_all_callees_in_expr(c, var_types, out);
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    self.collect_all_callees_in_expr(cond, var_types, out);
                    self.collect_all_callees_in_stmts(body, var_types, out);
                }
                StmtKind::For { iter, body, .. } => {
                    self.collect_all_callees_in_expr(iter, var_types, out);
                    self.collect_all_callees_in_stmts(body, var_types, out);
                }
                StmtKind::Defer(body) | StmtKind::Proof(body) => {
                    self.collect_all_callees_in_stmts(body, var_types, out);
                }
            }
        }
    }

    fn collect_all_callees_in_expr(
        &self,
        expr: &Expr,
        var_types: &HashMap<String, Ty>,
        out: &mut Vec<(String, Span)>,
    ) {
        match &expr.kind {
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if let Some((cname, _)) =
                    self.resolve_verified_callee(callee, None, &HashMap::new(), var_types)
                {
                    out.push((cname, expr.span));
                } else if let ExprKind::Ident(n) = &callee.kind {
                    out.push((n.clone(), expr.span));
                } else if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if let Some(dotted) = Self::extract_dotted_mod_path(base) {
                        let target_mod = self
                            .checked
                            .import_aliases
                            .get(&dotted)
                            .cloned()
                            .unwrap_or(dotted);
                        out.push((format!("{target_mod}::{field}"), expr.span));
                    }
                    self.collect_all_callees_in_expr(base, var_types, out);
                } else if let ExprKind::Path { base, member } = &callee.kind {
                    if let Some(dotted) = Self::extract_dotted_mod_path(base) {
                        let target_mod = self
                            .checked
                            .import_aliases
                            .get(&dotted)
                            .cloned()
                            .unwrap_or(dotted);
                        out.push((format!("{target_mod}::{member}"), expr.span));
                    }
                }
                for a in args {
                    self.collect_all_callees_in_expr(&a.value, var_types, out);
                }
                if let Some(b) = block {
                    self.collect_all_callees_in_stmts(&b.body, var_types, out);
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if let Some((cname, _)) =
                    self.resolve_verified_callee(expr, None, &HashMap::new(), var_types)
                {
                    out.push((cname, expr.span));
                } else if let Some(dotted) = Self::extract_dotted_mod_path(base) {
                    if self.known_modules.contains(&dotted) {
                        out.push((format!("{dotted}::{field}"), expr.span));
                    }
                }
                self.collect_all_callees_in_expr(base, var_types, out);
            }
            ExprKind::Binary { left, right, .. } => {
                self.collect_all_callees_in_expr(left, var_types, out);
                self.collect_all_callees_in_expr(right, var_types, out);
            }
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                self.collect_all_callees_in_expr(inner, var_types, out);
            }
            ExprKind::Index { base, index } => {
                self.collect_all_callees_in_expr(base, var_types, out);
                self.collect_all_callees_in_expr(index, var_types, out);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match &**cond {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        self.collect_all_callees_in_expr(e, var_types, out);
                    }
                }
                self.collect_all_callees_in_stmts(then_branch, var_types, out);
                for (ec, eb) in elsifs {
                    match ec {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            self.collect_all_callees_in_expr(e, var_types, out);
                        }
                    }
                    self.collect_all_callees_in_stmts(eb, var_types, out);
                }
                if let Some(eb) = else_branch {
                    self.collect_all_callees_in_stmts(eb, var_types, out);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.collect_all_callees_in_expr(scrutinee, var_types, out);
                for arm in arms {
                    self.collect_all_callees_in_stmts(&arm.body, var_types, out);
                }
            }
            ExprKind::OrControl { expr: inner, fallback } => {
                self.collect_all_callees_in_expr(inner, var_types, out);
                match fallback {
                    OrFallback::Expr(e) | OrFallback::Return(Some(e)) => {
                        self.collect_all_callees_in_expr(e, var_types, out);
                    }
                    OrFallback::Block(stmts) => {
                        self.collect_all_callees_in_stmts(stmts, var_types, out);
                    }
                    _ => {}
                }
            }
            ExprKind::Tuple(es) | ExprKind::ArrayLit(es) | ExprKind::Yield(es) => {
                for e in es {
                    self.collect_all_callees_in_expr(e, var_types, out);
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                self.collect_all_callees_in_expr(base, var_types, out);
                for (_, v) in updates {
                    self.collect_all_callees_in_expr(v, var_types, out);
                }
            }
            ExprKind::Lambda { body, block_body, .. } => {
                self.collect_all_callees_in_expr(body, var_types, out);
                if let Some(stmts) = block_body {
                    self.collect_all_callees_in_stmts(stmts, var_types, out);
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                self.collect_all_callees_in_stmts(body, var_types, out);
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    self.collect_all_callees_in_stmts(&arm.body, var_types, out);
                }
                self.collect_all_callees_in_stmts(fallback, var_types, out);
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    self.collect_all_callees_in_stmts(&arm.body, var_types, out);
                }
                self.collect_all_callees_in_stmts(fallback, var_types, out);
            }
            _ => {}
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
        loop_kont: Option<&LoopKont<'_>>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        let lower_branches = |c_v: VirExpr,
                              then_env: &HashMap<String, VirExpr>,
                              else_init_env: &HashMap<String, VirExpr>,
                              shadowed: &[(String, Option<VirExpr>)]| {
            let restore_env = |e: &HashMap<String, VirExpr>| -> HashMap<String, VirExpr> {
                if shadowed.is_empty() {
                    return e.clone();
                }
                let mut r = e.clone();
                for (name, prev) in shadowed {
                    if let Some(p) = prev {
                        r.insert(name.clone(), p.clone());
                    } else {
                        r.remove(name);
                    }
                }
                r
            };
            let on_then_ret = |v: VirExpr,
                               ast: Option<&Expr>,
                               e: &HashMap<String, VirExpr>,
                               t: &HashMap<String, Ty>| {
                let restored = restore_env(e);
                on_return(v, ast, &restored, t)
            };
            let on_then_fall = |v: VirExpr,
                                ast: Option<&Expr>,
                                e: &HashMap<String, VirExpr>,
                                t: &HashMap<String, Ty>| {
                let restored = restore_env(e);
                on_fallthrough(v, ast, &restored, t)
            };
            let on_then_break = |v: VirExpr,
                                 ast: Option<&Expr>,
                                 e: &HashMap<String, VirExpr>,
                                 t: &HashMap<String, Ty>| {
                let restored = restore_env(e);
                (loop_kont.unwrap().on_break)(v, ast, &restored, t)
            };
            let on_then_next = |v: VirExpr,
                                ast: Option<&Expr>,
                                e: &HashMap<String, VirExpr>,
                                t: &HashMap<String, Ty>| {
                let restored = restore_env(e);
                (loop_kont.unwrap().on_next)(v, ast, &restored, t)
            };
            let then_lk = loop_kont.map(|_| LoopKont {
                on_break: &on_then_break,
                on_next: &on_then_next,
            });
            let t_v = self.lower_stmts_cps(
                then_branch,
                then_env,
                var_types,
                default_val,
                &on_then_ret,
                &on_then_fall,
                then_lk.as_ref(),
            );
            let e_v = if let Some(((next_cond, next_then), rest)) = elsifs.split_first() {
                self.lower_if_cps(
                    next_cond,
                    next_then,
                    rest,
                    else_branch,
                    else_init_env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    on_fallthrough,
                )
            } else if let Some(eb) = else_branch {
                self.lower_stmts_cps(
                    eb,
                    else_init_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
                )
            } else {
                on_fallthrough(VirExpr::Unit, None, else_init_env, var_types)
            };
            VirExpr::ite(c_v, t_v, e_v)
        };
        match cond {
            IfCond::Expr(e)
                if expr_can_return(e) || (loop_kont.is_some() && expr_can_loop_ctrl(e)) =>
            {
                return self.lower_value_then(
                    e,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    &|c_v, _, after_env, _| lower_branches(c_v, after_env, after_env, &[]),
                );
            }
            IfCond::Binding { pattern, value }
                if expr_can_return(value) || (loop_kont.is_some() && expr_can_loop_ctrl(value)) =>
            {
                return self.lower_value_then(
                    value,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    &|_val, _, after_env, _| {
                        let mut then_env = after_env.clone();
                        let mut bound = Vec::new();
                        collect_pattern_idents(pattern, &mut bound);
                        let shadowed: Vec<(String, Option<VirExpr>)> = bound
                            .iter()
                            .map(|name| (name.clone(), after_env.get(name).cloned()))
                            .collect();
                        for name in bound {
                            then_env.insert(
                                name.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("bind_{name}"))),
                            );
                        }
                        lower_branches(self.opaque_bool("if_bind"), &then_env, after_env, &shadowed)
                    },
                );
            }
            _ => {}
        }
        let (c_v, then_env) = self.lower_if_cond_env(cond, env, var_types);
        let mut else_init_env = env.clone();
        let mut shadowed = Vec::new();
        match cond {
            IfCond::Expr(e) => self.havoc_mut_calls_in_expr(e, &mut else_init_env),
            IfCond::Binding { pattern, value } => {
                self.havoc_mut_calls_in_expr(value, &mut else_init_env);
                let mut bound = Vec::new();
                collect_pattern_idents(pattern, &mut bound);
                for name in bound {
                    shadowed.push((name.clone(), else_init_env.get(&name).cloned()));
                }
            }
        }
        lower_branches(c_v, &then_env, &else_init_env, &shadowed)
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
        loop_kont: Option<&LoopKont<'_>>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        if arms.is_empty() {
            return on_fallthrough(VirExpr::Unit, None, env, var_types);
        }
        let scrut_ty = self.infer_expr_ty(scrutinee, var_types);
        let lower_with_scrut = |scrut_v: VirExpr, after_env: &HashMap<String, VirExpr>| {
            if matches!(scrut_v, VirExpr::Var(_) | VirExpr::Ctor { .. }) {
                self.lower_match_arms_cps(
                    &scrut_v,
                    scrut_ty.as_ref(),
                    arms,
                    after_env,
                    var_types,
                    default_val,
                    false,
                    false,
                    on_return,
                    loop_kont,
                    on_fallthrough,
                )
            } else {
                let tmp = self.fresh_tmp("scrut");
                let body = self.lower_match_arms_cps(
                    &VirExpr::Var(tmp.clone()),
                    scrut_ty.as_ref(),
                    arms,
                    after_env,
                    var_types,
                    default_val,
                    false,
                    false,
                    on_return,
                    loop_kont,
                    on_fallthrough,
                );
                VirExpr::Let {
                    name: tmp,
                    val: Box::new(scrut_v),
                    body: Box::new(body),
                }
            }
        };
        if expr_can_return(scrutinee) || (loop_kont.is_some() && expr_can_loop_ctrl(scrutinee)) {
            return self.lower_value_then(
                scrutinee,
                env,
                var_types,
                default_val,
                on_return,
                loop_kont,
                &|scrut_v, _, after_env, _| lower_with_scrut(scrut_v, after_env),
            );
        }
        let scrut_v = self.lower_expr_internal(scrutinee, None, env, var_types);
        let mut after_env = env.clone();
        self.havoc_mut_calls_in_expr(scrutinee, &mut after_env);
        lower_with_scrut(scrut_v, &after_env)
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_match_arms_cps(
        &self,
        scrut: &VirExpr,
        scrut_ty: Option<&Ty>,
        arms: &[MatchArm],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        seen_bool_true: bool,
        seen_bool_false: bool,
        on_return: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        let Some((first, rest)) = arms.split_first() else {
            return on_fallthrough(
                VirExpr::Opaque(self.fresh_tmp("unmatched")),
                None,
                env,
                var_types,
            );
        };
        match &first.pattern {
            Pattern::Wildcard => self.lower_stmts_cps(
                &first.body,
                env,
                var_types,
                default_val,
                on_return,
                on_fallthrough,
                loop_kont,
            ),
            Pattern::Ident(name) if !self.consts.contains_key(name) => {
                let shadowed = vec![(name.clone(), env.get(name).cloned())];
                let restore = |e: &HashMap<String, VirExpr>| {
                    let mut r = e.clone();
                    for (k, prev) in &shadowed {
                        if let Some(p) = prev {
                            r.insert(k.clone(), p.clone());
                        } else {
                            r.remove(k);
                        }
                    }
                    r
                };
                let on_arm_ret = |v: VirExpr,
                                  ast: Option<&Expr>,
                                  e: &HashMap<String, VirExpr>,
                                  t: &HashMap<String, Ty>| {
                    on_return(v, ast, &restore(e), t)
                };
                let on_arm_fall = |v: VirExpr,
                                   ast: Option<&Expr>,
                                   e: &HashMap<String, VirExpr>,
                                   t: &HashMap<String, Ty>| {
                    on_fallthrough(v, ast, &restore(e), t)
                };
                let on_arm_break = |v: VirExpr,
                                    ast: Option<&Expr>,
                                    e: &HashMap<String, VirExpr>,
                                    t: &HashMap<String, Ty>| {
                    (loop_kont.unwrap().on_break)(v, ast, &restore(e), t)
                };
                let on_arm_next = |v: VirExpr,
                                   ast: Option<&Expr>,
                                   e: &HashMap<String, VirExpr>,
                                   t: &HashMap<String, Ty>| {
                    (loop_kont.unwrap().on_next)(v, ast, &restore(e), t)
                };
                let arm_lk = loop_kont.map(|_| LoopKont {
                    on_break: &on_arm_break,
                    on_next: &on_arm_next,
                });
                self.bind_ssa(name, scrut.clone(), env, |arm_env| {
                    self.lower_stmts_cps(
                        &first.body,
                        arm_env,
                        var_types,
                        default_val,
                        &on_arm_ret,
                        &on_arm_fall,
                        arm_lk.as_ref(),
                    )
                })
            }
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
                        loop_kont,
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
                    loop_kont,
                );
                let else_v = self.lower_match_arms_cps(
                    scrut,
                    scrut_ty,
                    rest,
                    env,
                    var_types,
                    default_val,
                    seen_bool_true || is_true,
                    seen_bool_false || is_false,
                    on_return,
                    loop_kont,
                    on_fallthrough,
                );
                VirExpr::ite(cond, then_v, else_v)
            }
            pat => {
                let mut bound_names = Vec::new();
                collect_pattern_bound_idents(pat, &self.consts, &mut bound_names);
                let shadowed: Vec<(String, Option<VirExpr>)> = bound_names
                    .iter()
                    .map(|b| (b.clone(), env.get(b).cloned()))
                    .collect();
                let restore = |e: &HashMap<String, VirExpr>| {
                    if shadowed.is_empty() {
                        return e.clone();
                    }
                    let mut r = e.clone();
                    for (k, prev) in &shadowed {
                        if let Some(p) = prev {
                            r.insert(k.clone(), p.clone());
                        } else {
                            r.remove(k);
                        }
                    }
                    r
                };
                let on_arm_ret = |v: VirExpr,
                                  ast: Option<&Expr>,
                                  e: &HashMap<String, VirExpr>,
                                  t: &HashMap<String, Ty>| {
                    on_return(v, ast, &restore(e), t)
                };
                let on_arm_fall = |v: VirExpr,
                                   ast: Option<&Expr>,
                                   e: &HashMap<String, VirExpr>,
                                   t: &HashMap<String, Ty>| {
                    on_fallthrough(v, ast, &restore(e), t)
                };
                let on_arm_break = |v: VirExpr,
                                    ast: Option<&Expr>,
                                    e: &HashMap<String, VirExpr>,
                                    t: &HashMap<String, Ty>| {
                    (loop_kont.unwrap().on_break)(v, ast, &restore(e), t)
                };
                let on_arm_next = |v: VirExpr,
                                   ast: Option<&Expr>,
                                   e: &HashMap<String, VirExpr>,
                                   t: &HashMap<String, Ty>| {
                    (loop_kont.unwrap().on_next)(v, ast, &restore(e), t)
                };
                let arm_lk = loop_kont.map(|_| LoopKont {
                    on_break: &on_arm_break,
                    on_next: &on_arm_next,
                });
                if let Some((cond, bindings)) =
                    self.lower_pattern_match(scrut, scrut_ty, pat, None, env, var_types)
                {
                    let mut arm_env = env.clone();
                    for (bname, bval) in bindings {
                        arm_env.insert(bname, bval);
                    }
                    let then_v = self.lower_stmts_cps(
                        &first.body,
                        &arm_env,
                        var_types,
                        default_val,
                        &on_arm_ret,
                        &on_arm_fall,
                        arm_lk.as_ref(),
                    );
                    let else_v = self.lower_match_arms_cps(
                        scrut,
                        scrut_ty,
                        rest,
                        env,
                        var_types,
                        default_val,
                        seen_bool_true,
                        seen_bool_false,
                        on_return,
                        loop_kont,
                        on_fallthrough,
                    );
                    VirExpr::ite(cond, then_v, else_v)
                } else {
                    let mut arm_env = env.clone();
                    for b in &bound_names {
                        arm_env.insert(
                            b.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("pat_{b}"))),
                        );
                    }
                    let then_v = self.lower_stmts_cps(
                        &first.body,
                        &arm_env,
                        var_types,
                        default_val,
                        &on_arm_ret,
                        &on_arm_fall,
                        arm_lk.as_ref(),
                    );
                    if pattern_is_irrefutable(pat, &self.consts) {
                        then_v
                    } else {
                        // Refutable but unsupported pattern: soundly model as opaque branch!
                        let else_v = self.lower_match_arms_cps(
                            scrut,
                            scrut_ty,
                            rest,
                            env,
                            var_types,
                            default_val,
                            seen_bool_true,
                            seen_bool_false,
                            on_return,
                            loop_kont,
                            on_fallthrough,
                        );
                        VirExpr::ite(self.opaque_bool("pat_match"), then_v, else_v)
                    }
                }
            }
        }
    }

    /// Soundly havoc mutable call targets while preserving modular struct invariants for
    /// verified mutating method calls on `@field` of `self` (and blocks whose ONLY mutation
    /// to `self` is verified, precondition-free method calls on `@field`).
    /// Returns `(next_env, pre_invs_to_prove, post_invs_to_assume)`.
    fn havoc_mut_calls_with_invs(
        &self,
        expr: &Expr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> (HashMap<String, VirExpr>, Vec<VirExpr>, Vec<VirExpr>) {
        if self.in_bool_obligation_cps.get() {
            if let ExprKind::Call {
                callee,
                args,
                block,
                ..
            } = &expr.kind
            {
                // Case 1: Direct verified mutating method call `@field.m!(args)` (no block)
                if block.is_none() {
                    if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                        if field.ends_with('!') {
                            if let ExprKind::FieldRef(fname) = &base.kind {
                                let args_touch_self = args.iter().any(|a| {
                                    let mut m = HashSet::new();
                                    collect_modified_vars_in_expr_with_muts(
                                        &a.value,
                                        Some(&self.mutating_self_fns),
                                        &mut m,
                                    );
                                    m.contains("self")
                                        || matches!(
                                            &a.value.kind,
                                            ExprKind::Unary {
                                                op: UnaryOp::Mut,
                                                expr: inner
                                            } if extract_root_ident(inner).as_deref() == Some("self")
                                        )
                                });
                                if !args_touch_self {
                                    if let Some((callee_full, _)) =
                                        self.resolve_verified_callee(callee, None, env, var_types)
                                    {
                                        if self.verified_fns.contains(&callee_full) {
                                            if let Some((field_ty, field_cenv)) =
                                                self.resolve_expr_type_and_const_env(base, var_types)
                                            {
                                                if self.type_has_any_struct_invariants(
                                                    &field_ty,
                                                    &mut HashSet::new(),
                                                ) {
                                                    let mut next_env = env.clone();
                                                    for a in args {
                                                        self.havoc_mut_calls_in_expr(
                                                            &a.value,
                                                            &mut next_env,
                                                        );
                                                    }
                                                    let cur_self = next_env
                                                        .get("self")
                                                        .cloned()
                                                        .unwrap_or_else(|| {
                                                            VirExpr::Var("self".to_string())
                                                        });
                                                    let cur_f = VirExpr::Field {
                                                        base: Box::new(cur_self.clone()),
                                                        field: fname.clone(),
                                                    };
                                                    let new_f = VirExpr::Var(
                                                        self.fresh_tmp(&format!("vmut_{fname}")),
                                                    );
                                                    let mut pre = Vec::new();
                                                    self.collect_all_struct_invariants_for(
                                                        &cur_f,
                                                        &field_ty,
                                                        &field_cenv,
                                                        var_types,
                                                        &mut pre,
                                                        &mut HashSet::new(),
                                                    );
                                                    let mut post = Vec::new();
                                                    self.collect_all_struct_invariants_for(
                                                        &new_f,
                                                        &field_ty,
                                                        &field_cenv,
                                                        var_types,
                                                        &mut post,
                                                        &mut HashSet::new(),
                                                    );
                                                    next_env.insert(
                                                        "self".to_string(),
                                                        VirExpr::StructUpdate {
                                                            base: Box::new(cur_self),
                                                            updates: vec![(fname.clone(), new_f)],
                                                        },
                                                    );
                                                    return (
                                                        next_env,
                                                        pre.into_iter().map(|(_, _, v)| v).collect(),
                                                        post.into_iter().map(|(_, _, v)| v).collect(),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                // Case 2: Combinator call with `block` (e.g. `32.times do ... @rx_buf.push!(b) end`)
                // whose ONLY mutations to `self` are verified, precondition-free method calls on `@field`.
                if let Some(b) = block {
                    let mut outer_mod = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        callee,
                        Some(&self.mutating_self_fns),
                        &mut outer_mod,
                    );
                    for a in args {
                        collect_modified_vars_in_expr_with_muts(
                            &a.value,
                            Some(&self.mutating_self_fns),
                            &mut outer_mod,
                        );
                    }
                    let callee_touches_self = outer_mod.contains("self")
                        || matches!(
                            &callee.kind,
                            ExprKind::FieldAccess { base, field, .. }
                                if field.ends_with('!')
                                    && extract_root_ident(base).as_deref() == Some("self")
                        );
                    if !callee_touches_self {
                        if let Some(mutated_fields) =
                            self.collect_block_verified_self_field_calls(&b.body, env, var_types)
                        {
                            if !mutated_fields.is_empty() {
                                let mut next_env = env.clone();
                                self.havoc_mut_calls_in_expr(callee, &mut next_env);
                                for a in args {
                                    self.havoc_mut_calls_in_expr(&a.value, &mut next_env);
                                }
                                let mut all_blk_mod = HashSet::new();
                                collect_modified_vars_in_stmts_with_muts(
                                    &b.body,
                                    Some(&self.mutating_self_fns),
                                    &mut all_blk_mod,
                                );
                                for v in all_blk_mod {
                                    if v != "self" {
                                        next_env.insert(
                                            v.clone(),
                                            VirExpr::Opaque(self.fresh_tmp(&format!("blk_{v}"))),
                                        );
                                    }
                                }
                                let mut cur_self = next_env
                                    .get("self")
                                    .cloned()
                                    .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                                let mut pre_invs = Vec::new();
                                let mut post_invs = Vec::new();
                                let mut sorted_fields: Vec<String> =
                                    mutated_fields.into_iter().collect();
                                sorted_fields.sort();
                                let mut all_resolved = true;
                                for fname in &sorted_fields {
                                    let fref = Expr {
                                        kind: ExprKind::FieldRef(fname.clone()),
                                        span: expr.span,
                                    };
                                    if let Some((field_ty, field_cenv)) =
                                        self.resolve_expr_type_and_const_env(&fref, var_types)
                                    {
                                        let cur_f = VirExpr::Field {
                                            base: Box::new(cur_self.clone()),
                                            field: fname.clone(),
                                        };
                                        let new_f = VirExpr::Var(
                                            self.fresh_tmp(&format!("vblk_{fname}")),
                                        );
                                        let mut pre = Vec::new();
                                        self.collect_all_struct_invariants_for(
                                            &cur_f,
                                            &field_ty,
                                            &field_cenv,
                                            var_types,
                                            &mut pre,
                                            &mut HashSet::new(),
                                        );
                                        let mut post = Vec::new();
                                        self.collect_all_struct_invariants_for(
                                            &new_f,
                                            &field_ty,
                                            &field_cenv,
                                            var_types,
                                            &mut post,
                                            &mut HashSet::new(),
                                        );
                                        pre_invs.extend(pre.into_iter().map(|(_, _, v)| v));
                                        post_invs.extend(post.into_iter().map(|(_, _, v)| v));
                                        cur_self = VirExpr::StructUpdate {
                                            base: Box::new(cur_self),
                                            updates: vec![(fname.clone(), new_f)],
                                        };
                                    } else {
                                        all_resolved = false;
                                        break;
                                    }
                                }
                                if all_resolved {
                                    next_env.insert("self".to_string(), cur_self);
                                    return (next_env, pre_invs, post_invs);
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut next_env = env.clone();
        self.havoc_mut_calls_in_expr(expr, &mut next_env);
        (next_env, Vec::new(), Vec::new())
    }

    /// Inspect a block body to check whether EVERY mutation of `self` inside the block is
    /// strictly a call `@field.m!(...)` where `m!` is a verified method with NO `requires`
    /// and NO `param_refinements`. Returns `Some(set_of_mutated_fields)` if sound, else `None`.
    fn collect_block_verified_self_field_calls(
        &self,
        stmts: &[Stmt],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> Option<HashSet<String>> {
        let mut fields = HashSet::new();
        for stmt in stmts {
            if !self.check_stmt_verified_self_calls(stmt, env, var_types, &mut fields) {
                return None;
            }
        }
        Some(fields)
    }

    fn check_stmt_verified_self_calls(
        &self,
        stmt: &Stmt,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        fields: &mut HashSet<String>,
    ) -> bool {
        match &stmt.kind {
            StmtKind::TypedLet { value, .. } => {
                self.check_expr_verified_self_calls(value, env, var_types, fields)
            }
            StmtKind::Assign { target, value, .. } => {
                let target_touches_self = match target {
                    AssignTarget::Expr(e) => extract_root_ident(e).as_deref() == Some("self"),
                    AssignTarget::Multi(ts) => ts
                        .iter()
                        .any(|t| extract_root_ident(t).as_deref() == Some("self")),
                    _ => false,
                };
                if target_touches_self {
                    return false;
                }
                self.check_expr_verified_self_calls(value, env, var_types, fields)
            }
            StmtKind::Expr(e) => self.check_expr_verified_self_calls(e, env, var_types, fields),
            StmtKind::Break { guard } | StmtKind::Next { guard } => match guard {
                None => true,
                Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => {
                    self.check_expr_verified_self_calls(c, env, var_types, fields)
                }
            },
            StmtKind::Return { value, guard } => {
                let g_ok = match guard {
                    None => true,
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => {
                        self.check_expr_verified_self_calls(c, env, var_types, fields)
                    }
                };
                let v_ok = value
                    .as_ref()
                    .map(|v| self.check_expr_verified_self_calls(v, env, var_types, fields))
                    .unwrap_or(true);
                g_ok && v_ok
            }
            StmtKind::Proof(_) => true,
            _ => {
                let mut m = HashSet::new();
                collect_modified_vars_in_stmts_with_muts(
                    std::slice::from_ref(stmt),
                    Some(&self.mutating_self_fns),
                    &mut m,
                );
                !m.contains("self")
            }
        }
    }

    fn check_expr_verified_self_calls(
        &self,
        expr: &Expr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        fields: &mut HashSet<String>,
    ) -> bool {
        match &expr.kind {
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if block.is_some() {
                    return false;
                }
                // Check args first: no `mut self` or `mut @field`, and recursively check arg exprs
                for a in args {
                    if let ExprKind::Unary {
                        op: UnaryOp::Mut,
                        expr: inner,
                    } = &a.value.kind
                    {
                        if extract_root_ident(inner).as_deref() == Some("self") {
                            return false;
                        }
                    }
                    if !self.check_expr_verified_self_calls(&a.value, env, var_types, fields) {
                        return false;
                    }
                }
                match &callee.kind {
                    ExprKind::FieldAccess { base, field, .. } => {
                        if field.ends_with('!') {
                            if let ExprKind::FieldRef(fname) = &base.kind {
                                let Some((callee_full, _)) =
                                    self.resolve_verified_callee(callee, None, env, var_types)
                                else {
                                    return false;
                                };
                                if !self.verified_fns.contains(&callee_full) {
                                    return false;
                                }
                                let Some(summary) = self.fn_summaries.get(&callee_full) else {
                                    return false;
                                };
                                if !summary.requires.is_empty()
                                    || !summary.param_refinements.is_empty()
                                {
                                    return false;
                                }
                                fields.insert(fname.clone());
                                true
                            } else {
                                extract_root_ident(base).as_deref() != Some("self")
                                    && self.check_expr_verified_self_calls(
                                        base, env, var_types, fields,
                                    )
                            }
                        } else {
                            // Non-`!` method call on self or @field: ensure it doesn't mutate self
                            if extract_root_ident(base).as_deref() == Some("self")
                                && self.mutating_self_fns.contains(field)
                            {
                                return false;
                            }
                            self.check_expr_verified_self_calls(base, env, var_types, fields)
                        }
                    }
                    ExprKind::Ident(name) => {
                        // Bare helper call (e.g. `regs_read_fr`): reject if it mutates self
                        !name.ends_with('!') && !self.mutating_self_fns.contains(name)
                    }
                    _ => self.check_expr_verified_self_calls(callee, env, var_types, fields),
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.check_expr_verified_self_calls(left, env, var_types, fields)
                    && self.check_expr_verified_self_calls(right, env, var_types, fields)
            }
            ExprKind::Unary {
                op: UnaryOp::Mut,
                expr: inner,
            } => extract_root_ident(inner).as_deref() != Some("self"),
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                self.check_expr_verified_self_calls(inner, env, var_types, fields)
            }
            ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                self.check_expr_verified_self_calls(base, env, var_types, fields)
            }
            ExprKind::Index { base, index } => {
                self.check_expr_verified_self_calls(base, env, var_types, fields)
                    && self.check_expr_verified_self_calls(index, env, var_types, fields)
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let c_ok = match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        self.check_expr_verified_self_calls(e, env, var_types, fields)
                    }
                };
                c_ok && then_branch
                    .iter()
                    .all(|s| self.check_stmt_verified_self_calls(s, env, var_types, fields))
                    && elsifs.iter().all(|(ec, eb)| {
                        let ec_ok = match ec {
                            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                                self.check_expr_verified_self_calls(e, env, var_types, fields)
                            }
                        };
                        ec_ok
                            && eb.iter().all(|s| {
                                self.check_stmt_verified_self_calls(s, env, var_types, fields)
                            })
                    })
                    && else_branch.as_deref().is_none_or(|eb| {
                        eb.iter()
                            .all(|s| self.check_stmt_verified_self_calls(s, env, var_types, fields))
                    })
            }
            ExprKind::Ident(name) => {
                // Zero-arg bare method call syntax (e.g. `regs_read_dr`): reject if mutating
                !self.mutating_self_fns.contains(name)
            }
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::StringLit(_)
            | ExprKind::Symbol(_)
            | ExprKind::Nil
            | ExprKind::FieldRef(_) => true,
            _ => {
                let mut m = HashSet::new();
                collect_modified_vars_in_expr_with_muts(
                    expr,
                    Some(&self.mutating_self_fns),
                    &mut m,
                );
                !m.contains("self")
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
                let checked_fn_sig = match &callee.kind {
                    ExprKind::Ident(n) => self.checked.functions.get(n),
                    ExprKind::FieldAccess { base, field, .. } => {
                        if let Some(dotted) = Self::extract_dotted_mod_path(base) {
                            let target_mod = self
                                .checked
                                .import_aliases
                                .get(&dotted)
                                .cloned()
                                .unwrap_or(dotted);
                            if self.known_modules.contains(&target_mod) {
                                self.checked.functions.get(field)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    }
                    ExprKind::Path { base, member } => {
                        if let Some(dotted) = Self::extract_dotted_mod_path(base) {
                            let target_mod = self
                                .checked
                                .import_aliases
                                .get(&dotted)
                                .cloned()
                                .unwrap_or(dotted);
                            if self.known_modules.contains(&target_mod) {
                                self.checked.functions.get(member)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                let method_field_name = match &callee.kind {
                    ExprKind::FieldAccess { field, .. } => Some(field.as_str()),
                    _ => None,
                };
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
                                let offset =
                                    usize::from(pi.first().is_some_and(|(pn, _, _)| pn == "self"));
                                pi.get(i + offset)
                            }
                        })
                        .map(|(_, mode, _)| *mode == ParamMode::Mut)
                        .unwrap_or(false)
                        || checked_fn_sig
                            .and_then(|sig| sig.params.get(i))
                            .map(|(mode, _, _)| *mode == ParamMode::Mut)
                            .unwrap_or(false)
                        || method_field_name.is_some_and(|mf| {
                            self.checked.methods.iter().any(|((_, m), sig)| {
                                m == mf
                                    && sig
                                        .params
                                        .get(i)
                                        .is_some_and(|(mode, _, _)| *mode == ParamMode::Mut)
                            })
                        });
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
                // Mutating method call (`obj.foo!(...)` or transitively self-mutating method) may mutate `obj`
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field.ends_with('!') || self.is_mutating_method_name(field) {
                        if let Some(root) = extract_root_ident(base) {
                            env.insert(
                                root.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("mutmethod_{root}"))),
                            );
                        }
                    }
                } else if let ExprKind::Ident(name) = &callee.kind {
                    if (name.ends_with('!') || self.is_mutating_method_name(name))
                        && (self.current_var_type_exprs.borrow().contains_key("self")
                            || env.contains_key("self"))
                    {
                        env.insert(
                            "self".to_string(),
                            VirExpr::Opaque(self.fresh_tmp("mutself_self")),
                        );
                    }
                }
                if let Some(b) = block {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_stmts_with_muts(
                        &b.body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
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
            ExprKind::FieldAccess { base, field, .. } => {
                self.havoc_mut_calls_in_expr(base, env);
                // Zero-arg mutating method call syntax (`obj.foo!` or `self.corrupt_leaf`)
                if field.ends_with('!') || self.is_mutating_method_on_expr(base, field) {
                    if let Some(root) = extract_root_ident(base) {
                        env.insert(
                            root.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("mutmethod_{root}"))),
                        );
                    }
                }
            }
            ExprKind::Path { base, .. } => {
                self.havoc_mut_calls_in_expr(base, env);
            }
            ExprKind::Ident(name) => {
                // Zero-arg bare method call syntax on `self` (e.g. `corrupt_leaf`)
                if (name.ends_with('!') || self.is_mutating_method_name(name))
                    && !env.contains_key(name)
                    && (self.current_var_type_exprs.borrow().contains_key("self")
                        || env.contains_key("self"))
                {
                    env.insert(
                        "self".to_string(),
                        VirExpr::Opaque(self.fresh_tmp("mutself_self")),
                    );
                }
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
                        collect_modified_vars_in_stmts_with_muts(
                            stmts,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        );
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
            ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
                let mut modified = HashSet::new();
                collect_modified_vars_in_stmts_with_muts(
                    body,
                    Some(&self.mutating_self_fns),
                    &mut modified,
                );
                for v in modified {
                    env.insert(
                        v.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("blk_{v}"))),
                    );
                }
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                let mut modified = HashSet::new();
                for arm in arms {
                    collect_modified_vars_in_stmts_with_muts(
                        &arm.body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                }
                collect_modified_vars_in_stmts_with_muts(
                    fallback,
                    Some(&self.mutating_self_fns),
                    &mut modified,
                );
                for v in modified {
                    env.insert(
                        v.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("cpu_{v}"))),
                    );
                }
            }
            _ => {}
        }
    }

    fn is_mutating_method_name(&self, name: &str) -> bool {
        self.mutating_self_fns.contains(name)
    }

    fn is_mutating_method_on_expr(&self, base: &Expr, field: &str) -> bool {
        if !self.mutating_self_fns.contains(field) {
            return false;
        }
        // Avoid confusing a struct field access with an unrelated struct's mutating method name.
        if let Some((bty, _)) = self.resolve_expr_type_and_const_env(base, &HashMap::new()) {
            let sname = self.resolve_type_name(&bty);
            if let Some(st) = self.structs.get(&sname) {
                if st.fields.iter().any(|f| f.name == field) {
                    return false;
                }
                return self
                    .mutating_self_fns
                    .contains(&format!("{sname}.{field}"));
            }
        }
        true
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
                let pre_left_env = env.clone();
                let pre_left_types = var_types.clone();
                self.collect_body_checks(left, guards, env, var_types, out);
                match op {
                    BinOp::And | BinOp::Implies => {
                        let saved = guards.len();
                        let g =
                            self.lower_expr_internal(left, None, &pre_left_env, &pre_left_types);
                        guards.push(g);
                        self.collect_body_checks(right, guards, env, var_types, out);
                        guards.truncate(saved);
                    }
                    BinOp::Or => {
                        let saved = guards.len();
                        let g =
                            self.lower_expr_internal(left, None, &pre_left_env, &pre_left_types);
                        guards.push(VirExpr::not(g));
                        self.collect_body_checks(right, guards, env, var_types, out);
                        guards.truncate(saved);
                    }
                    BinOp::Div | BinOp::Rem => {
                        let pre_right_env = env.clone();
                        let pre_right_types = var_types.clone();
                        self.collect_body_checks(right, guards, env, var_types, out);
                        let l =
                            self.lower_expr_internal(left, None, &pre_left_env, &pre_left_types);
                        let r =
                            self.lower_expr_internal(right, None, &pre_right_env, &pre_right_types);
                        let lhs_ty = self
                            .infer_expr_ty(left, &pre_left_types)
                            .or_else(|| self.infer_expr_ty(right, &pre_right_types));
                        let rhs_ty = self.infer_expr_ty(right, &pre_right_types);
                        let is_float_div = lhs_ty.as_ref().is_some_and(|t| t.is_float())
                            || rhs_ty.as_ref().is_some_and(|t| t.is_float());
                        if !is_float_div {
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
                    BinOp::Shl | BinOp::Shr => {
                        let pre_right_env = env.clone();
                        let pre_right_types = var_types.clone();
                        self.collect_body_checks(right, guards, env, var_types, out);
                        let l =
                            self.lower_expr_internal(left, None, &pre_left_env, &pre_left_types);
                        let r =
                            self.lower_expr_internal(right, None, &pre_right_env, &pre_right_types);
                        let lhs_ty = self.infer_expr_ty(left, &pre_left_types);
                        let bit_width: i64 = match lhs_ty.as_ref().map(|t| t.base_ty()) {
                            Some(Ty::Int8 | Ty::UInt8) => 8,
                            Some(Ty::Int16 | Ty::UInt16) => 16,
                            Some(Ty::Int32 | Ty::UInt32) => 32,
                            _ => 64,
                        };
                        out.casts.push(CastCheck {
                            expr: r.clone(),
                            min: BigInt::zero(),
                            max: BigInt::from_i64(bit_width - 1),
                            guards: guards.clone(),
                            span: expr.span,
                        });
                        if matches!(op, BinOp::Shl) && !self.in_spec_fn.get() && bit_width < 64 {
                            if let Some((lo, hi)) =
                                lhs_ty.as_ref().and_then(Self::int_range_for_ty)
                            {
                                let mut check_guards = guards.clone();
                                // If `left` is a lossless widening cast (e.g. `buf[i].to_u16`),
                                // propagate the narrower source type's exact range (e.g. `0..=255`).
                                let src_ty = match &left.kind {
                                    ExprKind::FieldAccess { base, field, .. }
                                        if matches!(
                                            field.as_str(),
                                            "to_u16" | "to_u32" | "to_u64" | "to_i16" | "to_i32" | "to_i64"
                                        ) =>
                                    {
                                        self.infer_expr_ty(base, &pre_left_types)
                                            .or_else(|| lhs_ty.clone())
                                    }
                                    _ => lhs_ty.clone(),
                                };
                                if let Some(st) = &src_ty {
                                    if matches!(
                                        l,
                                        VirExpr::Field { .. }
                                            | VirExpr::Select { .. }
                                            | VirExpr::FnCall { .. }
                                    ) {
                                        if let Some(b) = Self::int_bounds_for_ty(st, &l) {
                                            check_guards.push(b);
                                        }
                                    }
                                }
                                out.casts.push(CastCheck {
                                    expr: VirExpr::Shl(Box::new(l), Box::new(r)),
                                    min: lo,
                                    max: hi,
                                    guards: check_guards,
                                    span: expr.span,
                                });
                            }
                        }
                    }
                    BinOp::Add | BinOp::Sub | BinOp::Mul => {
                        let pre_right_env = env.clone();
                        let pre_right_types = var_types.clone();
                        self.collect_body_checks(right, guards, env, var_types, out);
                        if !self.in_spec_fn.get() {
                            let l_ty = self.infer_expr_ty(left, &pre_left_types);
                            let r_ty = self.infer_expr_ty(right, &pre_right_types);
                            let lhs_ty = l_ty.clone().or_else(|| r_ty.clone());
                            if let Some((lo, hi)) =
                                lhs_ty.as_ref().and_then(Self::int_range_for_ty)
                            {
                                let l = self.lower_expr_internal(
                                    left,
                                    None,
                                    &pre_left_env,
                                    &pre_left_types,
                                );
                                let r = self.lower_expr_internal(
                                    right,
                                    None,
                                    &pre_right_env,
                                    &pre_right_types,
                                );
                                let mut check_guards = guards.clone();
                                if let Some(lt) = &l_ty {
                                    if matches!(
                                        l,
                                        VirExpr::Field { .. }
                                            | VirExpr::Select { .. }
                                            | VirExpr::FnCall { .. }
                                    ) {
                                        if let Some(b) = Self::int_bounds_for_ty(lt, &l) {
                                            check_guards.push(b);
                                        }
                                    }
                                }
                                if let Some(rt) = &r_ty {
                                    if matches!(
                                        r,
                                        VirExpr::Field { .. }
                                            | VirExpr::Select { .. }
                                            | VirExpr::FnCall { .. }
                                    ) {
                                        if let Some(b) = Self::int_bounds_for_ty(rt, &r) {
                                            check_guards.push(b);
                                        }
                                    }
                                }
                                let res = match op {
                                    BinOp::Add => VirExpr::add(l, r),
                                    BinOp::Sub => VirExpr::sub(l, r),
                                    BinOp::Mul => VirExpr::mul(l, r),
                                    _ => unreachable!(),
                                };
                                out.casts.push(CastCheck {
                                    expr: res,
                                    min: lo,
                                    max: hi,
                                    guards: check_guards,
                                    span: expr.span,
                                });
                            }
                        }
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
            ExprKind::Unary { op, expr: inner } => {
                let pre_env = env.clone();
                let pre_types = var_types.clone();
                self.collect_body_checks(inner, guards, env, var_types, out);
                if matches!(op, UnaryOp::Neg) && !self.in_spec_fn.get() {
                    if let Some(ty) = self.infer_expr_ty(inner, &pre_types) {
                        if let Some((lo, hi)) = Self::int_range_for_ty(&ty) {
                            if !Self::is_unsigned_ty(&ty) {
                                let v = self.lower_expr_internal(
                                    inner,
                                    None,
                                    &pre_env,
                                    &pre_types,
                                );
                                out.casts.push(CastCheck {
                                    expr: VirExpr::Neg(Box::new(v)),
                                    min: lo,
                                    max: hi,
                                    guards: guards.clone(),
                                    span: expr.span,
                                });
                            }
                        }
                    }
                }
            }
            ExprKind::Spread(inner) => {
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
                // Check block body if present (havocing block params and variables modified across iterations)
                if let Some(b) = block {
                    let mut blk_env = env.clone();
                    let mut blk_mod = HashSet::new();
                    collect_modified_vars_in_stmts_with_muts(
                        &b.body,
                        Some(&self.mutating_self_fns),
                        &mut blk_mod,
                    );
                    for v in blk_mod {
                        blk_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("blk_loop_{v}"))),
                        );
                    }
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
                let pre_base_env = env.clone();
                let pre_base_types = var_types.clone();
                self.collect_body_checks(base, guards, env, var_types, out);
                if field == "to_u64_exact" {
                    let b_vir =
                        self.lower_expr_internal(base, None, &pre_base_env, &pre_base_types);
                    out.casts.push(CastCheck {
                        expr: b_vir,
                        min: BigInt::zero(),
                        max: u64_max(),
                        guards: guards.clone(),
                        span: expr.span,
                    });
                } else if field == "to_i64_exact"
                    || (field == "to_int"
                        && !self.in_spec_fn.get()
                        && matches!(
                            self.infer_expr_ty(base, &pre_base_types)
                                .as_ref()
                                .map(|t| t.base_ty()),
                            Some(Ty::UInt64)
                        ))
                {
                    let b_vir =
                        self.lower_expr_internal(base, None, &pre_base_env, &pre_base_types);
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
                let pre_env = env.clone();
                let pre_types = var_types.clone();
                self.collect_body_checks(base, guards, env, var_types, out);
                self.collect_body_checks(index, guards, env, var_types, out);
                if matches!(
                    self.infer_expr_ty(base, &pre_types)
                        .as_ref()
                        .map(|t| t.base_ty()),
                    Some(Ty::GpuSlice(_))
                ) {
                    let b_vir =
                        self.lower_expr_internal(base, None, &pre_env, &pre_types);
                    let idx_vir =
                        self.lower_expr_internal(index, None, &pre_env, &pre_types);
                    let len_vir = VirExpr::Field {
                        base: Box::new(b_vir),
                        field: "size".to_string(),
                    };
                    let goal = VirExpr::and(
                        VirExpr::ge(idx_vir.clone(), VirExpr::int(0)),
                        VirExpr::lt(idx_vir, len_vir),
                    );
                    out.extra.push(ExtraCheck {
                        name_suffix: format!("gpu_bounds_{}", out.extra.len()),
                        kind: ObligationKind::GpuBoundsSafe,
                        extra_params: Vec::new(),
                        guards: guards.clone(),
                        goal,
                        span: expr.span,
                    });
                }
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
                let pre_env = env.clone();
                let pre_types = var_types.clone();
                self.collect_body_checks(inner, guards, env, var_types, out);
                let (ok_cond, _) = self.lower_or_control_probe(inner, &pre_env, &pre_types);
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
                        OrFallback::Expr(e) => collect_modified_vars_in_expr_with_muts(
                            e,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        ),
                        OrFallback::Block(stmts) => collect_modified_vars_in_stmts_with_muts(
                            stmts,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        ),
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
            ExprKind::Lambda {
                params,
                body,
                block_body,
                ..
            } => {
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
                if let Some(stmts) = block_body {
                    let _ = self.collect_body_checks_block(
                        stmts,
                        &mut empty_guards,
                        &mut l_env,
                        &mut l_types,
                        out,
                    );
                } else {
                    self.collect_body_checks(body, &mut empty_guards, &mut l_env, &mut l_types, out);
                }
            }
            ExprKind::FastMathBlock { body } => {
                let _ = self.collect_body_checks_block(body, guards, env, var_types, out);
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    let mut a_env = env.clone();
                    let mut a_types = var_types.clone();
                    let _ = self.collect_body_checks_block(
                        &arm.body,
                        guards,
                        &mut a_env,
                        &mut a_types,
                        out,
                    );
                }
                let mut f_env = env.clone();
                let mut f_types = var_types.clone();
                let _ = self.collect_body_checks_block(
                    fallback,
                    guards,
                    &mut f_env,
                    &mut f_types,
                    out,
                );
            }
            ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
                // Trusted/saturating block: havoc any variables it modifies soundly
                let mut modified = HashSet::new();
                collect_modified_vars_in_stmts_with_muts(
                    body,
                    Some(&self.mutating_self_fns),
                    &mut modified,
                );
                for v in modified {
                    env.insert(
                        v.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("trusted_{v}"))),
                    );
                }
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    let mut a_env = env.clone();
                    let mut a_types = var_types.clone();
                    let _ = self.collect_body_checks_block(
                        &arm.body,
                        guards,
                        &mut a_env,
                        &mut a_types,
                        out,
                    );
                }
                let mut f_env = env.clone();
                let mut f_types = var_types.clone();
                let _ = self.collect_body_checks_block(
                    fallback,
                    guards,
                    &mut f_env,
                    &mut f_types,
                    out,
                );
                let mut modified = HashSet::new();
                for arm in arms {
                    collect_modified_vars_in_stmts_with_muts(
                        &arm.body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                }
                collect_modified_vars_in_stmts_with_muts(
                    fallback,
                    Some(&self.mutating_self_fns),
                    &mut modified,
                );
                for v in modified {
                    env.insert(
                        v.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("cpu_{v}"))),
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
        let (first_cond_vir, mut then_env, first_shadowed) = match cond {
            IfCond::Expr(ce) => {
                let pre_env = env.clone();
                let pre_types = var_types.clone();
                self.collect_body_checks(ce, guards, env, var_types, out);
                let g = self.lower_expr_internal(ce, None, &pre_env, &pre_types);
                (Some(g), env.clone(), Vec::new())
            }
            IfCond::Binding { pattern, value } => {
                self.collect_body_checks(value, guards, env, var_types, out);
                let mut te = env.clone();
                let mut bound = Vec::new();
                collect_pattern_idents(pattern, &mut bound);
                let shadowed: Vec<(String, Option<VirExpr>)> = bound
                    .iter()
                    .map(|b| (b.clone(), env.get(b).cloned()))
                    .collect();
                for b in bound {
                    te.insert(b.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("bind_{b}"))));
                }
                (None, te, shadowed)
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
        for (b, prev) in first_shadowed {
            if let Some(p) = prev {
                then_env.insert(b, p);
            } else {
                then_env.remove(&b);
            }
        }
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
            let (ec_vir, mut eb_env, eb_shadowed) = match ec {
                IfCond::Expr(ce) => {
                    let pre_env = env.clone();
                    let pre_types = var_types.clone();
                    self.collect_body_checks(ce, guards, env, var_types, out);
                    let g = self.lower_expr_internal(ce, None, &pre_env, &pre_types);
                    (Some(g), env.clone(), Vec::new())
                }
                IfCond::Binding { pattern, value } => {
                    self.collect_body_checks(value, guards, env, var_types, out);
                    let mut ee = env.clone();
                    let mut bound = Vec::new();
                    collect_pattern_idents(pattern, &mut bound);
                    let shadowed: Vec<(String, Option<VirExpr>)> = bound
                        .iter()
                        .map(|b| (b.clone(), env.get(b).cloned()))
                        .collect();
                    for b in bound {
                        ee.insert(b.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("bind_{b}"))));
                    }
                    (None, ee, shadowed)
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
            for (b, prev) in eb_shadowed {
                if let Some(p) = prev {
                    eb_env.insert(b, p);
                } else {
                    eb_env.remove(&b);
                }
            }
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
        if (surviving.len() == 1 && neg_guards_for_after.len() == (1 + elsifs.len()))
            || (!neg_guards_for_after.is_empty() && elsifs.is_empty() && else_branch.is_none())
        {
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
        let pre_env = env.clone();
        let pre_types = var_types.clone();
        self.collect_body_checks(scrutinee, guards, env, var_types, out);
        let scrut_vir = self.lower_expr_internal(scrutinee, None, &pre_env, &pre_types);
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
                Pattern::Ident(name) if !self.consts.contains_key(name) => {
                    let prev = env.get(name).cloned();
                    let mut arm_env = env.clone();
                    arm_env.insert(name.clone(), scrut_vir.clone());
                    let mut arm_types = var_types.clone();
                    if let Some(st) = self.infer_expr_ty(scrutinee, &pre_types) {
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
                        // Restore shadowed outer binding or remove pattern-local binding
                        if let Some(p) = prev {
                            arm_env.insert(name.clone(), p);
                        } else {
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
                    collect_pattern_bound_idents(pat, &self.consts, &mut bound);
                    let prevs: Vec<(String, Option<VirExpr>)> = bound
                        .iter()
                        .map(|b| (b.clone(), env.get(b).cloned()))
                        .collect();
                    for b in &bound {
                        arm_env.insert(
                            b.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("pat_{b}"))),
                        );
                    }
                    let mut arm_types = var_types.clone();
                    let scrut_ty = self.infer_expr_ty(scrutinee, &pre_types);
                    if let Some((cond, bindings)) = self.lower_pattern_match(
                        &scrut_vir,
                        scrut_ty.as_ref(),
                        pat,
                        None,
                        env,
                        var_types,
                    ) {
                        for (bname, bval) in bindings {
                            arm_env.insert(bname, bval);
                        }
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
                            for (b, prev) in prevs {
                                if let Some(p) = prev {
                                    arm_env.insert(b, p);
                                } else {
                                    arm_env.remove(&b);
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
                            for (b, prev) in prevs {
                                if let Some(p) = prev {
                                    arm_env.insert(b, p);
                                } else {
                                    arm_env.remove(&b);
                                }
                            }
                            surviving.push((None, arm_env));
                        }
                        if pattern_is_irrefutable(pat, &self.consts) {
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

    fn resolve_module_fn_name(&self, base: &Expr, member: &str) -> Option<String> {
        let dotted = Self::extract_dotted_mod_path(base)?;
        let target_mod = self
            .checked
            .import_aliases
            .get(&dotted)
            .cloned()
            .or_else(|| {
                if self.known_modules.contains(&dotted) {
                    Some(dotted.clone())
                } else {
                    None
                }
            })?;
        let qualified = format!("{target_mod}::{member}");
        if self.fn_summaries.contains_key(&qualified) {
            return Some(qualified);
        }
        if self.checked.program.module.as_deref() == Some(target_mod.as_str())
            && self.fn_summaries.contains_key(member)
        {
            return Some(member.to_string());
        }
        None
    }

    fn resolve_verified_callee_name_only(&self, callee: &Expr) -> Option<String> {
        match &callee.kind {
            ExprKind::Ident(name) if name != "old" && self.fn_summaries.contains_key(name) => {
                Some(name.clone())
            }
            ExprKind::FieldAccess { base, field, .. } => self.resolve_module_fn_name(base, field),
            ExprKind::Path { base, member } => self.resolve_module_fn_name(base, member),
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
                let root_is_local = Self::extract_dotted_mod_path(base)
                    .and_then(|d| d.split('.').next().map(str::to_string))
                    .is_some_and(|r| env.contains_key(&r) || var_types.contains_key(&r));
                if !root_is_local {
                    if let Some(mod_fn) = self.resolve_module_fn_name(base, field) {
                        return Some((mod_fn, None));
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
            ExprKind::Path { base, member } => self
                .resolve_module_fn_name(base, member)
                .map(|n| (n, None)),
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
                        let pre_env = local_env.clone();
                        let pre_types = local_types.clone();
                        self.collect_body_checks(cond, guards, local_env, local_types, out);
                        let g = self.lower_expr_internal(cond, None, &pre_env, &pre_types);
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
                        let pre_env = local_env.clone();
                        let pre_types = local_types.clone();
                        self.collect_body_checks(cond, guards, local_env, local_types, out);
                        let g = self.lower_expr_internal(cond, None, &pre_env, &pre_types);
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
                StmtKind::While {
                    cond,
                    contracts,
                    body,
                } => {
                    let invariants: Vec<&ContractClause> = contracts
                        .iter()
                        .filter(|c| matches!(c.kind, ContractKind::Invariant))
                        .collect();
                    let decreases_clauses: Vec<&ContractClause> = contracts
                        .iter()
                        .filter(|c| matches!(c.kind, ContractKind::Decreases))
                        .collect();

                    if !invariants.is_empty() || !decreases_clauses.is_empty() {
                        let mut iter_mod = HashSet::new();
                        let mut break_mod = HashSet::new();
                        collect_modified_vars_in_expr_with_muts(
                            cond,
                            Some(&self.mutating_self_fns),
                            &mut iter_mod,
                        );
                        let (_, body_has_break) = collect_backedge_modified_vars_with_muts(
                            body,
                            Some(&self.mutating_self_fns),
                            &self.consts,
                            &mut iter_mod,
                            &mut break_mod,
                        );
                        let (cond_has_break, cond_has_next) = expr_scan_loop_ctrl(cond);
                        let has_break = body_has_break || cond_has_break;

                        // 1. Loop invariant initiation: each invariant must hold on entry
                        for inv in &invariants {
                            let init_goal =
                                self.lower_expr_internal(&inv.expr, None, local_env, local_types);
                            out.extra.push(ExtraCheck {
                                name_suffix: "loop_inv_init".to_string(),
                                kind: ObligationKind::LoopInvariantInit,
                                extra_params: Vec::new(),
                                guards: guards.clone(),
                                goal: init_goal,
                                span: inv.span,
                            });
                        }

                        // 2. Build symbolic loop-head state for inductive step
                        let mut head_env = local_env.clone();
                        let mut head_guards = guards.clone();
                        let mut head_extra_params = Vec::new();
                        let mut sorted_mod: Vec<String> = iter_mod.iter().cloned().collect();
                        sorted_mod.sort();
                        for v in &sorted_mod {
                            let fname = self.fresh_tmp(&format!("while_{v}"));
                            let fresh = VirExpr::Var(fname.clone());
                            if let Some(ty) = local_types.get(v) {
                                let vty = match ty.base_ty() {
                                    Ty::Bool => VirType::Bool,
                                    Ty::Unit => VirType::Unit,
                                    Ty::Struct { name, .. } => VirType::Struct(name.clone()),
                                    _ => VirType::Int,
                                };
                                head_extra_params.push((fname, vty));
                                if let Some(b) = Self::int_bounds_for_ty(ty.base_ty(), &fresh) {
                                    head_guards.push(b);
                                }
                            } else {
                                head_extra_params.push((fname, VirType::Int));
                            }
                            head_env.insert(v.clone(), fresh);
                        }
                        for inv in &invariants {
                            head_guards.push(self.lower_expr_internal(
                                &inv.expr,
                                None,
                                &head_env,
                                local_types,
                            ));
                        }

                        // Check cond under loop invariants (without `cond` itself)
                        let while_saved = guards.len();
                        guards.clear();
                        guards.extend(head_guards.iter().cloned());
                        let mut loop_env = head_env.clone();
                        let mut loop_types = local_types.clone();
                        self.collect_body_checks(cond, guards, &mut loop_env, &mut loop_types, out);
                        let cond_vir = self.lower_expr_internal(cond, None, &head_env, local_types);
                        head_guards.push(cond_vir.clone());
                        guards.push(cond_vir);
                        let _ = self.collect_body_checks_block(
                            body,
                            guards,
                            &mut loop_env,
                            &mut loop_types,
                            out,
                        );
                        guards.truncate(while_saved);

                        // 3. Loop invariant preservation on every non-returning, non-breaking path
                        // (both normal fallthrough AND `next` / `or next` back-edges!)
                        // Apply any mutations occurring in `cond` before entering `body`!
                        let mut after_cond_env = head_env.clone();
                        self.havoc_mut_calls_in_expr(cond, &mut after_cond_env);
                        let mut cond_mod = HashSet::new();
                        collect_modified_vars_in_expr_with_muts(
                            cond,
                            Some(&self.mutating_self_fns),
                            &mut cond_mod,
                        );
                        for v in &cond_mod {
                            after_cond_env.insert(
                                v.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("cond_mut_{v}"))),
                            );
                        }
                        let prev_bool_cps = self.in_bool_obligation_cps.replace(true);
                        let noop_cont = |_: VirExpr,
                                         _: Option<&Expr>,
                                         _: &HashMap<String, VirExpr>,
                                         _: &HashMap<String, Ty>| {
                            VirExpr::Bool(true)
                        };
                        for inv in &invariants {
                            let eval_preserve = |_: VirExpr,
                                                 _: Option<&Expr>,
                                                 back_env: &HashMap<String, VirExpr>,
                                                 back_types: &HashMap<String, Ty>| {
                                self.lower_expr_internal(&inv.expr, None, back_env, back_types)
                            };
                            let lk = LoopKont {
                                on_break: &noop_cont,
                                on_next: &eval_preserve,
                            };
                            let mut goal = self.lower_stmts_cps(
                                body,
                                &after_cond_env,
                                local_types,
                                &VirExpr::Unit,
                                &noop_cont,
                                &eval_preserve,
                                Some(&lk),
                            );
                            if cond_has_next {
                                goal = VirExpr::and(
                                    eval_preserve(
                                        VirExpr::Unit,
                                        None,
                                        &after_cond_env,
                                        local_types,
                                    ),
                                    goal,
                                );
                            }
                            out.extra.push(ExtraCheck {
                                name_suffix: "loop_inv_preserve".to_string(),
                                kind: ObligationKind::LoopInvariantPreserve,
                                extra_params: head_extra_params.clone(),
                                guards: head_guards.clone(),
                                goal,
                                span: inv.span,
                            });
                        }

                        // 4. Loop decreases (termination): 0 <= m_after < m_before on EVERY back-edge
                        // (including `next` / `or next` inside body or cond!)
                        for dec in &decreases_clauses {
                            let m_before =
                                self.lower_expr_internal(&dec.expr, None, &head_env, local_types);
                            let eval_dec = |_: VirExpr,
                                            _: Option<&Expr>,
                                            back_env: &HashMap<String, VirExpr>,
                                            back_types: &HashMap<String, Ty>| {
                                let m_after =
                                    self.lower_expr_internal(&dec.expr, None, back_env, back_types);
                                VirExpr::and(
                                    VirExpr::le(VirExpr::int(0), m_after.clone()),
                                    VirExpr::lt(m_after, m_before.clone()),
                                )
                            };
                            let lk = LoopKont {
                                on_break: &noop_cont,
                                on_next: &eval_dec,
                            };
                            let mut goal = self.lower_stmts_cps(
                                body,
                                &after_cond_env,
                                local_types,
                                &VirExpr::Unit,
                                &noop_cont,
                                &eval_dec,
                                Some(&lk),
                            );
                            if cond_has_next {
                                goal = VirExpr::and(
                                    eval_dec(VirExpr::Unit, None, &after_cond_env, local_types),
                                    goal,
                                );
                            }
                            out.extra.push(ExtraCheck {
                                name_suffix: "loop_decreases".to_string(),
                                kind: ObligationKind::LoopDecreases,
                                extra_params: head_extra_params.clone(),
                                guards: head_guards.clone(),
                                goal,
                                span: dec.span,
                            });
                        }
                        self.in_bool_obligation_cps.set(prev_bool_cps);

                        // 5. Post-loop environment & guards
                        if !has_break {
                            for v in &sorted_mod {
                                let fresh = VirExpr::Var(self.fresh_tmp(&format!("post_while_{v}")));
                                if let Some(ty) = local_types.get(v) {
                                    if let Some(b) = Self::int_bounds_for_ty(ty.base_ty(), &fresh) {
                                        guards.push(b);
                                    }
                                }
                                local_env.insert(v.clone(), fresh);
                            }
                            for inv in &invariants {
                                guards.push(self.lower_expr_internal(
                                    &inv.expr,
                                    None,
                                    local_env,
                                    local_types,
                                ));
                            }
                            let exit_cond =
                                self.lower_expr_internal(cond, None, local_env, local_types);
                            guards.push(VirExpr::not(exit_cond));
                            self.havoc_mut_calls_in_expr(cond, local_env);
                            for v in &cond_mod {
                                local_env.insert(
                                    v.clone(),
                                    VirExpr::Opaque(self.fresh_tmp(&format!("post_cond_{v}"))),
                                );
                            }
                        } else {
                            let mut all_mod = HashSet::new();
                            collect_modified_vars_in_expr_with_muts(
                                cond,
                                Some(&self.mutating_self_fns),
                                &mut all_mod,
                            );
                            collect_modified_vars_in_stmts_with_muts(
                                body,
                                Some(&self.mutating_self_fns),
                                &mut all_mod,
                            );
                            for v in &all_mod {
                                local_env.insert(
                                    v.clone(),
                                    VirExpr::Opaque(self.fresh_tmp(&format!("post_while_{v}"))),
                                );
                            }
                        }
                    } else {
                        // Loop without invariants: soundly havoc all modified variables
                        let mut modified = HashSet::new();
                        collect_modified_vars_in_expr_with_muts(
                            cond,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        );
                        collect_modified_vars_in_stmts_with_muts(
                            body,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        );

                        let mut loop_env = local_env.clone();
                        for v in &modified {
                            loop_env.insert(
                                v.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("while_{v}"))),
                            );
                        }
                        let mut loop_types = local_types.clone();
                        let while_saved = guards.len();
                        let pre_cond_env = loop_env.clone();
                        let pre_cond_types = loop_types.clone();
                        self.collect_body_checks(cond, guards, &mut loop_env, &mut loop_types, out);
                        let cond_vir =
                            self.lower_expr_internal(cond, None, &pre_cond_env, &pre_cond_types);
                        guards.push(cond_vir);
                        let _ = self.collect_body_checks_block(
                            body,
                            guards,
                            &mut loop_env,
                            &mut loop_types,
                            out,
                        );
                        guards.truncate(while_saved);

                        for v in &modified {
                            local_env.insert(
                                v.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("post_while_{v}"))),
                            );
                        }
                    }
                }
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                } => {
                    let pre_iter_env = local_env.clone();
                    let pre_iter_types = local_types.clone();
                    self.collect_body_checks(iter, guards, local_env, local_types, out);

                    // Lower range bounds from pre-iter state BEFORE havocing loop variables
                    let range_bounds = match (&pattern, &iter.kind) {
                        (
                            Pattern::Ident(var_name),
                            ExprKind::Range {
                                start,
                                end,
                                inclusive,
                            },
                        ) => {
                            let s = start.as_deref().map(|e| {
                                self.lower_expr_internal(e, None, &pre_iter_env, &pre_iter_types)
                            });
                            let e = end.as_deref().map(|e| {
                                self.lower_expr_internal(e, None, &pre_iter_env, &pre_iter_types)
                            });
                            Some((var_name.clone(), s, e, *inclusive))
                        }
                        _ => None,
                    };

                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        iter,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    collect_modified_vars_in_stmts_with_muts(
                        body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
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
                    collect_modified_vars_in_stmts_with_muts(
                        &stmts[idx + 1..],
                        Some(&self.mutating_self_fns),
                        &mut later_modified,
                    );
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
                    let prev_spec = self.in_spec_fn.replace(true);
                    let mut p_env = local_env.clone();
                    let mut p_types = local_types.clone();
                    for p_stmt in body {
                        self.check_proof_lemma_stmt(p_stmt, guards, &p_env, &p_types, out);
                    }
                    let _ = self.collect_body_checks_block(
                        body,
                        guards,
                        &mut p_env,
                        &mut p_types,
                        out,
                    );
                    self.in_spec_fn.set(prev_spec);
                }
            }
        }
        guards.truncate(saved_len);
        always_returns
    }

    fn check_proof_lemma_stmt(
        &self,
        stmt: &Stmt,
        guards: &[VirExpr],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) {
        let StmtKind::Expr(expr) = &stmt.kind else {
            return;
        };
        let ExprKind::Call { callee, args, .. } = &expr.kind else {
            return;
        };
        let is_sum_two_updates = match &callee.kind {
            ExprKind::FieldAccess { base, field, .. } => {
                field == "lemma_sum_two_updates"
                    && matches!(&base.kind, ExprKind::Ident(s) if s == "Seq")
            }
            ExprKind::Path { base, member } => {
                member == "lemma_sum_two_updates"
                    && matches!(&base.kind, ExprKind::Ident(s) if s == "Seq")
            }
            _ => false,
        };
        if !is_sum_two_updates || args.len() != 5 {
            return;
        }

        // Unwrap `.view` on the sequence argument
        let seq_ast = match &args[0].value.kind {
            ExprKind::FieldAccess { base, field, .. } if field == "view" => base.as_ref(),
            _ => &args[0].value,
        };
        let raw_arr = self.lower_expr_internal(seq_ast, None, env, var_types);
        let arr_vir = simplify_field_projections(&raw_arr);
        let len_vir = simplify_field_projections(&self.array_len_expr(
            seq_ast,
            &arr_vir,
            env,
            var_types,
        ));
        let i_v = self.lower_expr_internal(&args[1].value, None, env, var_types);
        let di_v = self.lower_expr_internal(&args[2].value, None, env, var_types);
        let j_v = self.lower_expr_internal(&args[3].value, None, env, var_types);
        let dj_v = self.lower_expr_internal(&args[4].value, None, env, var_types);

        // Preconditions: 0 <= i < len && 0 <= j < len && i != j
        let mut goal = VirExpr::and(
            VirExpr::and(
                VirExpr::le(VirExpr::int(0), i_v.clone()),
                VirExpr::lt(i_v.clone(), len_vir.clone()),
            ),
            VirExpr::and(
                VirExpr::and(
                    VirExpr::le(VirExpr::int(0), j_v.clone()),
                    VirExpr::lt(j_v.clone(), len_vir),
                ),
                VirExpr::ne(i_v.clone(), j_v.clone()),
            ),
        );

        // Relate two explicit stores s' = store(store(s0, idx1, e1), idx2, e2) to (i, di) and (j, dj)
        if let VirExpr::Store {
            array: inner1,
            index: idx2,
            value: e2,
        } = &arr_vir
        {
            if let VirExpr::Store {
                array: s0,
                index: idx1,
                value: e1,
            } = inner1.as_ref()
            {
                let field_opt = match (e1.as_ref(), e2.as_ref()) {
                    (
                        VirExpr::StructUpdate { updates: u1, .. },
                        VirExpr::StructUpdate { updates: u2, .. },
                    ) if u1.len() == 1 && u2.len() == 1 && u1[0].0 == u2[0].0 => {
                        Some(u1[0].0.clone())
                    }
                    _ => None,
                };
                let proj = |e: &VirExpr| -> VirExpr {
                    match &field_opt {
                        Some(f) => VirExpr::Field {
                            base: Box::new(e.clone()),
                            field: f.clone(),
                        },
                        None => e.clone(),
                    }
                };
                let d1 = VirExpr::sub(
                    proj(e1),
                    proj(&VirExpr::select((**s0).clone(), (**idx1).clone())),
                );
                let d2 = VirExpr::sub(
                    proj(e2),
                    proj(&VirExpr::select((**s0).clone(), (**idx2).clone())),
                );
                let order_ij = VirExpr::and(
                    VirExpr::and(
                        VirExpr::eq((**idx1).clone(), i_v.clone()),
                        VirExpr::eq((**idx2).clone(), j_v.clone()),
                    ),
                    VirExpr::and(
                        VirExpr::eq(d1.clone(), di_v.clone()),
                        VirExpr::eq(d2.clone(), dj_v.clone()),
                    ),
                );
                let order_ji = VirExpr::and(
                    VirExpr::and(
                        VirExpr::eq((**idx1).clone(), j_v),
                        VirExpr::eq((**idx2).clone(), i_v),
                    ),
                    VirExpr::and(VirExpr::eq(d1, dj_v), VirExpr::eq(d2, di_v)),
                );
                goal = VirExpr::and(goal, VirExpr::or(order_ij, order_ji));
            } else {
                // Only one store present; the unmatched index must have zero delta
                let field_opt = match e2.as_ref() {
                    VirExpr::StructUpdate { updates: u, .. } if u.len() == 1 => {
                        Some(u[0].0.clone())
                    }
                    _ => None,
                };
                let proj = |e: &VirExpr| -> VirExpr {
                    match &field_opt {
                        Some(f) => VirExpr::Field {
                            base: Box::new(e.clone()),
                            field: f.clone(),
                        },
                        None => e.clone(),
                    }
                };
                let d_actual = VirExpr::sub(
                    proj(e2),
                    proj(&VirExpr::select((**inner1).clone(), (**idx2).clone())),
                );
                let match_i = VirExpr::and(
                    VirExpr::eq((**idx2).clone(), i_v),
                    VirExpr::and(
                        VirExpr::eq(d_actual.clone(), di_v.clone()),
                        VirExpr::eq(dj_v.clone(), VirExpr::int(0)),
                    ),
                );
                let match_j = VirExpr::and(
                    VirExpr::eq((**idx2).clone(), j_v),
                    VirExpr::and(
                        VirExpr::eq(d_actual, dj_v),
                        VirExpr::eq(di_v, VirExpr::int(0)),
                    ),
                );
                goal = VirExpr::and(goal, VirExpr::or(match_i, match_j));
            }
        } else {
            // No stores applied to the sequence: both deltas must be 0
            goal = VirExpr::and(
                goal,
                VirExpr::and(
                    VirExpr::eq(di_v, VirExpr::int(0)),
                    VirExpr::eq(dj_v, VirExpr::int(0)),
                ),
            );
        }

        out.extra.push(ExtraCheck {
            name_suffix: "proof_lemma".to_string(),
            kind: ObligationKind::ProofLemma {
                lemma: "Seq.lemma_sum_two_updates".to_string(),
            },
            extra_params: Vec::new(),
            guards: guards.to_vec(),
            goal,
            span: stmt.span,
        });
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
            ExprKind::Nil => VirExpr::ctor("None", Vec::new()),
            ExprKind::Ident(name) => {
                if name == "self" {
                    if let Some(rep) = self_replacement {
                        return rep.clone();
                    }
                }
                if let Some(mapped) = env.get(name) {
                    mapped.clone()
                } else if !var_types.contains_key(name) {
                    if name == "Unit" {
                        return VirExpr::Unit;
                    }
                    if name == "None" {
                        return VirExpr::ctor("None", Vec::new());
                    }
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
                        ("Int128" | "I128", "MIN") => {
                            return VirExpr::Int(BigInt::from_i128(i128::MIN));
                        }
                        ("Int128" | "I128", "MAX") => {
                            return VirExpr::Int(BigInt::from_i128(i128::MAX));
                        }
                        ("UInt128" | "U128", "MAX") => {
                            return VirExpr::Int(BigInt::from_u128(u128::MAX));
                        }
                        ("UInt128" | "U128", "MIN") => return VirExpr::int(0),
                        ("Int64" | "I64" | "Int" | "ISize", "MIN") => return VirExpr::Int(i64_min()),
                        ("Int64" | "I64" | "Int" | "ISize", "MAX") => return VirExpr::Int(i64_max()),
                        ("UInt64" | "U64" | "UInt" | "Size" | "USize", "MAX") => {
                            return VirExpr::Int(u64_max());
                        }
                        ("UInt64" | "U64" | "UInt" | "Size" | "USize", "MIN") => {
                            return VirExpr::int(0)
                        }
                        ("Int32" | "I32", "MIN") => return VirExpr::int(i32::MIN as i64),
                        ("Int32" | "I32", "MAX") => return VirExpr::int(i32::MAX as i64),
                        ("UInt32" | "U32", "MAX") => {
                            return VirExpr::Int(BigInt::from_u64(u32::MAX as u64))
                        }
                        ("UInt32" | "U32", "MIN") => return VirExpr::int(0),
                        ("Int16" | "I16", "MIN") => return VirExpr::int(i16::MIN as i64),
                        ("Int16" | "I16", "MAX") => return VirExpr::int(i16::MAX as i64),
                        ("UInt16" | "U16", "MAX") => return VirExpr::int(u16::MAX as i64),
                        ("UInt16" | "U16", "MIN") => return VirExpr::int(0),
                        ("Int8" | "I8", "MIN") => return VirExpr::int(-128),
                        ("Int8" | "I8", "MAX") => return VirExpr::int(127),
                        ("UInt8" | "U8" | "Byte", "MAX") => return VirExpr::int(255),
                        ("UInt8" | "U8" | "Byte", "MIN") => return VirExpr::int(0),
                        _ => {}
                    }
                    if self.enums.contains_key(b) {
                        return VirExpr::ctor(format!("{b}::{member}"), Vec::new());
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
                if matches!(&base.kind, ExprKind::Ident(b) if b == "gpu")
                    && !env.contains_key("gpu")
                {
                    let gpu_var = match field.as_str() {
                        "id" | "global_id" | "global_id_x" => Some("__gpu_id"),
                        "block_id" | "block_id_x" => Some("__gpu_block_id_x"),
                        "thread_id" | "thread_id_x" => Some("__gpu_thread_id_x"),
                        "block_dim" | "block_dim_x" => Some("__gpu_block_dim_x"),
                        "grid_dim" | "grid_dim_x" => Some("__gpu_grid_dim_x"),
                        "block_id_y" => Some("__gpu_block_id_y"),
                        "thread_id_y" => Some("__gpu_thread_id_y"),
                        "block_dim_y" => Some("__gpu_block_dim_y"),
                        "grid_dim_y" => Some("__gpu_grid_dim_y"),
                        "subgroup_size" => Some("__gpu_subgroup_size"),
                        "lane_id" => Some("__gpu_lane_id"),
                        _ => None,
                    };
                    if let Some(gv) = gpu_var {
                        return VirExpr::Var(gv.to_string());
                    }
                }
                if field == "len"
                    && matches!(
                        self.infer_expr_ty(base, var_types)
                            .as_ref()
                            .map(|t| t.base_ty()),
                        Some(Ty::GpuSlice(_) | Ty::Array(_))
                    )
                {
                    return VirExpr::Field {
                        base: Box::new(self.lower_expr_with_consts(
                            base,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        )),
                        field: "size".to_string(),
                    };
                }
                if let Some((const_key, (_, const_expr))) =
                    self.resolve_module_const(base, field, Some(env), Some(var_types))
                {
                    if active_consts.insert(const_key.clone()) {
                        let v = self.lower_expr_with_consts(
                            const_expr,
                            None,
                            &HashMap::new(),
                            &HashMap::new(),
                            active_consts,
                        );
                        active_consts.remove(&const_key);
                        return v;
                    }
                }
                if field == "sum" {
                    if let Some(seq_sum) = self.try_lower_seq_sum(
                        base,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    ) {
                        return seq_sum;
                    }
                }
                if field == "to_int"
                    || field == "to_i128"
                    || field == "to_u64_exact"
                    || field == "to_i64_exact"
                {
                    let non_int = matches!(
                        self.infer_expr_ty(base, var_types).as_ref().map(|t| t.base_ty()),
                        Some(
                            Ty::Float64
                                | Ty::Float32
                                | Ty::String
                                | Ty::Str
                                | Ty::Bytes
                                | Ty::Bool
                                | Ty::Char
                        )
                    );
                    if !non_int {
                        return self.lower_expr_with_consts(
                            base,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        );
                    }
                }
                let lossless_widen = matches!(
                    (
                        field.as_str(),
                        self.infer_expr_ty(base, var_types)
                            .as_ref()
                            .map(|t| t.base_ty()),
                    ),
                    ("to_u16", Some(Ty::UInt8))
                        | ("to_u32", Some(Ty::UInt8 | Ty::UInt16))
                        | (
                            "to_u64" | "to_size" | "to_usize",
                            Some(Ty::UInt8 | Ty::UInt16 | Ty::UInt32)
                        )
                        | ("to_i16", Some(Ty::Int8 | Ty::UInt8))
                        | ("to_i32", Some(Ty::Int8 | Ty::UInt8 | Ty::Int16 | Ty::UInt16))
                        | (
                            "to_i64",
                            Some(
                                Ty::Int8
                                    | Ty::UInt8
                                    | Ty::Int16
                                    | Ty::UInt16
                                    | Ty::Int32
                                    | Ty::UInt32
                            ),
                        )
                );
                if lossless_widen {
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
                        // Preserve alpha-renamed quantifier bindings (`__q_*`) inside `old(...)`
                        // while clearing local SSA bindings so `old(x)` refers to entry-state `x`.
                        let q_env: HashMap<String, VirExpr> = env
                            .iter()
                            .filter(|(_, v)| {
                                matches!(v, VirExpr::Var(vn) if vn.starts_with("__q_"))
                            })
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect();
                        return self.lower_expr_with_consts(
                            &args[0].value,
                            self_replacement,
                            &q_env,
                            var_types,
                            active_consts,
                        );
                    }
                    if matches!(name.as_str(), "Ok" | "Err" | "Some") && args.len() == 1 {
                        let inner = self.lower_expr_with_consts(
                            &args[0].value,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        );
                        return VirExpr::ctor(name.clone(), vec![inner]);
                    }
                    // Struct literal constructor `MyStruct(f1: v1, ...)`
                    if let Some(st) = self.structs.get(name) {
                        if let Some(fields) = self.lower_struct_ctor_args(
                            st,
                            args,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        ) {
                            return VirExpr::StructLit {
                                name: name.clone(),
                                fields,
                            };
                        }
                    }
                }
                // Enum tuple variant constructor `EnumName::Variant(args...)`
                if let ExprKind::Path { base, member } = &callee.kind {
                    if let ExprKind::Ident(en) = &base.kind {
                        if self.enums.contains_key(en) {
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
                            return VirExpr::ctor(format!("{en}::{member}"), lowered_args);
                        }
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
                    // Struct auto-constructor `MyStruct.new(field: val, ...)` (when no custom `def new`)
                    if field == "new" {
                        if let ExprKind::Ident(st_name) = &base.kind {
                            if !self
                                .checked
                                .methods
                                .contains_key(&(st_name.clone(), "new".to_string()))
                            {
                                if let Some(st) = self.structs.get(st_name) {
                                    if let Some(fields) = self.lower_struct_ctor_args(
                                        st,
                                        args,
                                        self_replacement,
                                        env,
                                        var_types,
                                        active_consts,
                                    ) {
                                        return VirExpr::StructLit {
                                            name: st_name.clone(),
                                            fields,
                                        };
                                    }
                                }
                            }
                        }
                    }
                    // Sequence boolean count: `arr.view.count(|u| !u)` / `arr.count(|u| u)`
                    if field == "count" && args.len() == 1 {
                        if let Some(target) = extract_count_bool_lambda(&args[0].value) {
                            let arr_ast = match &base.kind {
                                ExprKind::FieldAccess {
                                    base: inner,
                                    field: f2,
                                    ..
                                } if f2 == "view" => inner.as_ref(),
                                _ => base.as_ref(),
                            };
                            let arr_vir = self.lower_expr_with_consts(
                                arr_ast,
                                self_replacement,
                                env,
                                var_types,
                                active_consts,
                            );
                            let len_vir = self.array_len_expr(arr_ast, &arr_vir, env, var_types);
                            return VirExpr::CountBool {
                                array: Box::new(arr_vir),
                                len: Box::new(len_vir),
                                target,
                            };
                        }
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
                    &|v, _, _, _| v,
                    None,
                    &|v, _, _, _| v,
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
                    &|v, _, _, _| v,
                    None,
                    &|v, _, _, _| v,
                )
            }
            ExprKind::Index { base, index } => {
                let arr = self.lower_expr_with_consts(
                    base,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                let idx = self.lower_expr_with_consts(
                    index,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                VirExpr::select(arr, idx)
            }
            ExprKind::Forall { var, domain, body } => {
                if let ExprKind::Range {
                    start: Some(lo),
                    end: Some(hi),
                    inclusive,
                } = &domain.kind
                {
                    let lo_v = self.lower_expr_with_consts(
                        lo,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    );
                    let raw_hi_v = self.lower_expr_with_consts(
                        hi,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    );
                    // Honor Demantoid range semantics: `..` and `..=` are inclusive (`[lo, hi]`
                    // == `[lo, hi + 1)`), while `...` is exclusive (`[lo, hi)`).
                    let hi_v = if *inclusive {
                        VirExpr::add(raw_hi_v, VirExpr::int(1))
                    } else {
                        raw_hi_v
                    };
                    // Alpha-rename binder to a fresh name so outer SSA expressions referencing
                    // `var` can never be captured by the quantifier.
                    let qv = self.fresh_tmp(&format!("q_{var}"));
                    let mut q_env = env.clone();
                    q_env.insert(var.clone(), VirExpr::Var(qv.clone()));
                    let mut q_types = var_types.clone();
                    q_types.insert(var.clone(), Ty::Int64);
                    let body_v = self.lower_expr_with_consts(
                        body,
                        self_replacement,
                        &q_env,
                        &q_types,
                        active_consts,
                    );
                    VirExpr::ForallRange {
                        var: qv,
                        lo: Box::new(lo_v),
                        hi: Box::new(hi_v),
                        body: Box::new(body_v),
                    }
                } else {
                    VirExpr::Opaque(self.fresh_tmp("forall"))
                }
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

    fn try_lower_seq_sum(
        &self,
        base: &Expr,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        active_consts: &mut HashSet<String>,
    ) -> Option<VirExpr> {
        // Pattern 1: `arr(.view)?.map(|a| a.field(.to_int)?).sum`
        if let ExprKind::Call { callee, args, .. } = &base.kind {
            if args.len() == 1 {
                if let ExprKind::FieldAccess {
                    base: map_recv,
                    field: map_f,
                    ..
                } = &callee.kind
                {
                    if map_f == "map" {
                        if let Some(field_opt) = extract_sum_field_lambda(&args[0].value) {
                            let arr_ast = match &map_recv.kind {
                                ExprKind::FieldAccess {
                                    base: inner,
                                    field: f2,
                                    ..
                                } if f2 == "view" => inner.as_ref(),
                                _ => map_recv.as_ref(),
                            };
                            let arr_vir = self.lower_expr_with_consts(
                                arr_ast,
                                self_replacement,
                                env,
                                var_types,
                                active_consts,
                            );
                            let len_vir = self.array_len_expr(arr_ast, &arr_vir, env, var_types);
                            return Some(VirExpr::SeqSum {
                                array: Box::new(arr_vir),
                                len: Box::new(len_vir),
                                field: field_opt,
                            });
                        }
                    }
                }
            }
        }
        // Pattern 2: `arr.view.sum` (direct sum of integer array)
        if let ExprKind::FieldAccess {
            base: inner,
            field: f2,
            ..
        } = &base.kind
        {
            if f2 == "view" {
                let arr_vir = self.lower_expr_with_consts(
                    inner,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                let len_vir = self.array_len_expr(inner, &arr_vir, env, var_types);
                return Some(VirExpr::SeqSum {
                    array: Box::new(arr_vir),
                    len: Box::new(len_vir),
                    field: None,
                });
            }
        }
        None
    }

    fn lower_struct_ctor_args(
        &self,
        st: &StructDecl,
        args: &[Arg],
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        active_consts: &mut HashSet<String>,
    ) -> Option<Vec<(String, VirExpr)>> {
        let mut fields = Vec::with_capacity(args.len());
        for (idx, arg) in args.iter().enumerate() {
            let fname = if let Some(n) = &arg.name {
                n.clone()
            } else {
                st.fields.get(idx)?.name.clone()
            };
            let fval = self.lower_expr_with_consts(
                &arg.value,
                self_replacement,
                env,
                var_types,
                active_consts,
            );
            fields.push((fname, fval));
        }
        Some(fields)
    }

    fn resolve_const_pattern_variant<'b>(
        &'b self,
        path: &'b [String],
        args: &[Pattern],
        scrut_ty: Option<&Ty>,
    ) -> Option<(&'b str, &'b Expr)> {
        if path.len() != 1 || !args.is_empty() {
            return None;
        }
        let name = path[0].as_str();
        let is_ty_variant = match scrut_ty.map(|t| t.base_ty()) {
            Some(Ty::Option(_)) => name == "None",
            Some(Ty::Result(_, _)) => matches!(name, "Ok" | "Err"),
            Some(Ty::Enum(ename)) => self
                .enums
                .get(ename)
                .is_some_and(|en| en.variants.iter().any(|v| v.name == name)),
            Some(_) => false,
            None => {
                matches!(name, "None" | "Some" | "Ok" | "Err")
                    || self
                        .enums
                        .values()
                        .any(|en| en.variants.iter().any(|v| v.name == name))
            }
        };
        if !is_ty_variant {
            if let Some((_, const_expr)) = self.consts.get(name) {
                return Some((name, const_expr));
            }
        }
        None
    }

    fn lower_pattern_match(
        &self,
        scrut: &VirExpr,
        scrut_ty: Option<&Ty>,
        pat: &Pattern,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> Option<(VirExpr, Vec<(String, VirExpr)>)> {
        match pat {
            Pattern::Wildcard => Some((VirExpr::Bool(true), Vec::new())),
            Pattern::Ident(name) => {
                if let Some((_, const_expr)) = self.consts.get(name) {
                    let mut active = HashSet::new();
                    active.insert(name.clone());
                    let cv = self.lower_expr_with_consts(
                        const_expr,
                        None,
                        &HashMap::new(),
                        &HashMap::new(),
                        &mut active,
                    );
                    Some((VirExpr::eq(scrut.clone(), cv), Vec::new()))
                } else {
                    Some((VirExpr::Bool(true), vec![(name.clone(), scrut.clone())]))
                }
            }
            Pattern::Literal(lit_expr) => {
                let lit_v = self.lower_expr_internal(lit_expr, self_replacement, env, var_types);
                Some((VirExpr::eq(scrut.clone(), lit_v), Vec::new()))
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
                Some((VirExpr::and(VirExpr::le(sv, scrut.clone()), hi), Vec::new()))
            }
            Pattern::Or(pats) => {
                let mut conds = Vec::with_capacity(pats.len());
                for p in pats {
                    let (c, binds) = self.lower_pattern_match(
                        scrut,
                        scrut_ty,
                        p,
                        self_replacement,
                        env,
                        var_types,
                    )?;
                    if !binds.is_empty() {
                        return None;
                    }
                    conds.push(c);
                }
                let cond = conds
                    .into_iter()
                    .reduce(VirExpr::or)
                    .unwrap_or(VirExpr::Bool(false));
                Some((cond, Vec::new()))
            }
            Pattern::Variant { path, args } => {
                if let Some((cname, const_expr)) =
                    self.resolve_const_pattern_variant(path, args, scrut_ty)
                {
                    let mut active = HashSet::new();
                    active.insert(cname.to_string());
                    let cv = self.lower_expr_with_consts(
                        const_expr,
                        None,
                        &HashMap::new(),
                        &HashMap::new(),
                        &mut active,
                    );
                    return Some((VirExpr::eq(scrut.clone(), cv), Vec::new()));
                }
                let tag = if path.len() == 1 {
                    let vname = &path[0];
                    match scrut_ty.map(|t| t.base_ty()) {
                        Some(Ty::Enum(en)) => format!("{en}::{vname}"),
                        Some(Ty::Option(_)) if vname == "Some" || vname == "None" => vname.clone(),
                        Some(Ty::Result(_, _)) if vname == "Ok" || vname == "Err" => vname.clone(),
                        _ if matches!(vname.as_str(), "Some" | "None" | "Ok" | "Err") => {
                            vname.clone()
                        }
                        _ => return None,
                    }
                } else {
                    path.join("::")
                };
                let mut cond = VirExpr::is_variant(scrut.clone(), tag.clone());
                let mut bindings = Vec::new();
                for (idx, arg_pat) in args.iter().enumerate() {
                    let proj = VirExpr::ctor_arg(scrut.clone(), tag.clone(), idx);
                    let arg_ty = match (scrut_ty.map(|t| t.base_ty()), path.last().map(|s| s.as_str()), idx) {
                        (Some(Ty::Option(inner)), Some("Some"), 0) => Some(inner.as_ref()),
                        (Some(Ty::Result(ok, _)), Some("Ok"), 0) => Some(ok.as_ref()),
                        (Some(Ty::Result(_, err)), Some("Err"), 0) => Some(err.as_ref()),
                        _ => None,
                    };
                    let (sub_cond, sub_binds) = self.lower_pattern_match(
                        &proj,
                        arg_ty,
                        arg_pat,
                        self_replacement,
                        env,
                        var_types,
                    )?;
                    if sub_cond != VirExpr::Bool(true) {
                        cond = VirExpr::and(cond, sub_cond);
                    }
                    bindings.extend(sub_binds);
                }
                Some((cond, bindings))
            }
            Pattern::Tuple(_) => None,
        }
    }
}

enum LValueStep<'a> {
    Field(String),
    Index(&'a Expr),
}

#[derive(Clone)]
enum ResolvedLValueStep {
    Field(String),
    Index(VirExpr),
}

fn vir_expr_mentions_any(expr: &VirExpr, names: &HashSet<String>) -> bool {
    match expr {
        VirExpr::Var(v) => names.contains(v),
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Opaque(_) => false,
        VirExpr::Not(e)
        | VirExpr::Neg(e)
        | VirExpr::IsVariant { expr: e, .. }
        | VirExpr::CtorArg { expr: e, .. }
        | VirExpr::Field { base: e, .. } => vir_expr_mentions_any(e, names),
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
        | VirExpr::Implies(a, b)
        | VirExpr::Select { array: a, index: b }
        | VirExpr::CountBool { array: a, len: b, .. }
        | VirExpr::SeqSum { array: a, len: b, .. } => {
            vir_expr_mentions_any(a, names) || vir_expr_mentions_any(b, names)
        }
        VirExpr::Ite(cond, then_e, else_e) => {
            vir_expr_mentions_any(cond, names)
                || vir_expr_mentions_any(then_e, names)
                || vir_expr_mentions_any(else_e, names)
        }
        VirExpr::Let { name, val, body } => {
            vir_expr_mentions_any(val, names)
                || (!names.contains(name) && vir_expr_mentions_any(body, names))
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            vir_expr_mentions_any(array, names)
                || vir_expr_mentions_any(index, names)
                || vir_expr_mentions_any(value, names)
        }
        VirExpr::ForallRange { var, lo, hi, body } => {
            vir_expr_mentions_any(lo, names)
                || vir_expr_mentions_any(hi, names)
                || (!names.contains(var) && vir_expr_mentions_any(body, names))
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(|a| vir_expr_mentions_any(a, names))
        }
        VirExpr::StructLit { fields, .. } => {
            fields.iter().any(|(_, v)| vir_expr_mentions_any(v, names))
        }
        VirExpr::StructUpdate { base, updates } => {
            vir_expr_mentions_any(base, names)
                || updates.iter().any(|(_, v)| vir_expr_mentions_any(v, names))
        }
    }
}

fn extract_lvalue_path(expr: &Expr) -> Option<(String, Vec<LValueStep<'_>>)> {
    let mut steps = Vec::new();
    let mut cur = expr;
    loop {
        match &cur.kind {
            ExprKind::FieldAccess { base, field, .. } => {
                steps.push(LValueStep::Field(field.clone()));
                cur = base;
            }
            ExprKind::Index { base, index } => {
                steps.push(LValueStep::Index(index));
                cur = base;
            }
            ExprKind::Ident(name) => {
                if steps.is_empty() {
                    return None;
                }
                steps.reverse();
                return Some((name.clone(), steps));
            }
            ExprKind::FieldRef(field) => {
                steps.push(LValueStep::Field(field.clone()));
                steps.reverse();
                return Some(("self".to_string(), steps));
            }
            _ => return None,
        }
    }
}

fn is_optional_type_expr(ty: &TypeExpr) -> bool {
    match &ty.kind {
        TypeKind::Optional(_) => true,
        TypeKind::Named { path, .. } => path.last().map(String::as_str) == Some("Option"),
        TypeKind::Mut(inner) => is_optional_type_expr(inner),
        _ => false,
    }
}

fn simplify_field_projections(expr: &VirExpr) -> VirExpr {
    match expr {
        VirExpr::Field { base, field } => {
            let sb = simplify_field_projections(base);
            match sb {
                VirExpr::StructUpdate {
                    base: inner,
                    updates,
                } => {
                    for (fname, fval) in updates.into_iter().rev() {
                        if fname == *field {
                            return simplify_field_projections(&fval);
                        }
                    }
                    simplify_field_projections(&VirExpr::Field {
                        base: inner,
                        field: field.clone(),
                    })
                }
                VirExpr::StructLit { fields, .. } => {
                    for (fname, fval) in fields.into_iter().rev() {
                        if fname == *field {
                            return simplify_field_projections(&fval);
                        }
                    }
                    VirExpr::Field {
                        base: Box::new(simplify_field_projections(base)),
                        field: field.clone(),
                    }
                }
                VirExpr::Store { array, .. } if field == "size" || field == "len" => {
                    simplify_field_projections(&VirExpr::Field {
                        base: array,
                        field: field.clone(),
                    })
                }
                other => VirExpr::Field {
                    base: Box::new(other),
                    field: field.clone(),
                },
            }
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::store(
            simplify_field_projections(array),
            simplify_field_projections(index),
            simplify_field_projections(value),
        ),
        VirExpr::Select { array, index } => VirExpr::select(
            simplify_field_projections(array),
            simplify_field_projections(index),
        ),
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(simplify_field_projections(base)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), simplify_field_projections(v)))
                .collect(),
        },
        _ => expr.clone(),
    }
}

fn extract_count_bool_lambda(expr: &Expr) -> Option<bool> {
    let ExprKind::Lambda {
        params,
        body,
        block_body: None,
        ..
    } = &expr.kind
    else {
        return None;
    };
    if params.len() != 1 {
        return None;
    }
    let p = &params[0];
    match &body.kind {
        ExprKind::Ident(n) if n == p => Some(true),
        ExprKind::Unary {
            op: UnaryOp::Not,
            expr: inner,
        } if matches!(&inner.kind, ExprKind::Ident(n) if n == p) => Some(false),
        ExprKind::Binary {
            op: BinOp::Eq,
            left,
            right,
        } => match (&left.kind, &right.kind) {
            (ExprKind::Ident(n), ExprKind::BoolLit(b))
            | (ExprKind::BoolLit(b), ExprKind::Ident(n))
                if n == p =>
            {
                Some(*b)
            }
            _ => None,
        },
        _ => None,
    }
}

fn extract_sum_field_lambda(expr: &Expr) -> Option<Option<String>> {
    let ExprKind::Lambda {
        params,
        body,
        block_body: None,
        ..
    } = &expr.kind
    else {
        return None;
    };
    if params.len() != 1 {
        return None;
    }
    let p = &params[0];
    // Strip only lossless integer widening wrappers (`.to_int` / `.to_i128`);
    // NEVER strip `.to_i64` which truncates/wraps `UInt64` values!
    let inner = match &body.kind {
        ExprKind::FieldAccess { base, field, .. }
            if field == "to_int" || field == "to_i128" =>
        {
            base.as_ref()
        }
        _ => body.as_ref(),
    };
    match &inner.kind {
        ExprKind::Ident(n) if n == p => Some(None),
        ExprKind::FieldAccess { base, field, .. }
            if matches!(&base.kind, ExprKind::Ident(n) if n == p) =>
        {
            Some(Some(field.clone()))
        }
        _ => None,
    }
}

/// Collect variables modified on paths that can reach the loop back-edge (`iter_mod`)
/// vs paths that reach `break` (`break_mod`). Returns `(always_exits_loop, has_break)`.
fn collect_backedge_modified_vars_with_muts(
    stmts: &[Stmt],
    mut_fns: Option<&HashSet<String>>,
    consts: &HashMap<String, (TypeExpr, Expr)>,
    iter_mod: &mut HashSet<String>,
    break_mod: &mut HashSet<String>,
) -> (bool, bool) {
    let (exits, has_break, _) =
        collect_backedge_modified_vars_inner(stmts, mut_fns, consts, iter_mod, break_mod);
    (exits, has_break)
}

/// Returns `(always_exits_loop_or_continues, has_break, has_next)`.
fn collect_backedge_modified_vars_inner(
    stmts: &[Stmt],
    mut_fns: Option<&HashSet<String>>,
    consts: &HashMap<String, (TypeExpr, Expr)>,
    iter_mod: &mut HashSet<String>,
    break_mod: &mut HashSet<String>,
) -> (bool, bool, bool) {
    let mut path_mod = HashSet::new();
    let mut has_break = false;
    let mut has_next = false;
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    let (vb, vn) = expr_scan_loop_ctrl(v);
                    if vb {
                        has_break = true;
                        break_mod.extend(path_mod.iter().cloned());
                    }
                    if vn {
                        has_next = true;
                        iter_mod.extend(path_mod.iter().cloned());
                    }
                }
                match guard {
                    None => {
                        // Unconditional return exits the function; prior mutations on this path
                        // do NOT reach the loop back-edge (unless an earlier `next` already flushed them).
                        return (true, has_break, has_next);
                    }
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => {
                        collect_modified_vars_in_expr_with_muts(c, mut_fns, &mut path_mod);
                        let (cb, cn) = expr_scan_loop_ctrl(c);
                        if cb {
                            has_break = true;
                            break_mod.extend(path_mod.iter().cloned());
                        }
                        if cn {
                            has_next = true;
                            iter_mod.extend(path_mod.iter().cloned());
                        }
                    }
                }
            }
            StmtKind::Break { guard } => {
                has_break = true;
                match guard {
                    None => {
                        break_mod.extend(path_mod);
                        return (true, true, has_next);
                    }
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => {
                        collect_modified_vars_in_expr_with_muts(c, mut_fns, &mut path_mod);
                        let (_, cn) = expr_scan_loop_ctrl(c);
                        if cn {
                            has_next = true;
                            iter_mod.extend(path_mod.iter().cloned());
                        }
                        break_mod.extend(path_mod.iter().cloned());
                    }
                }
            }
            StmtKind::Next { guard } => {
                has_next = true;
                match guard {
                    None => {
                        iter_mod.extend(path_mod);
                        return (true, has_break, true);
                    }
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => {
                        collect_modified_vars_in_expr_with_muts(c, mut_fns, &mut path_mod);
                        let (cb, _) = expr_scan_loop_ctrl(c);
                        if cb {
                            has_break = true;
                            break_mod.extend(path_mod.iter().cloned());
                        }
                        iter_mod.extend(path_mod.iter().cloned());
                    }
                }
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
                match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        collect_modified_vars_in_expr_with_muts(e, mut_fns, &mut path_mod);
                        let (cb, cn) = expr_scan_loop_ctrl(e);
                        if cb {
                            has_break = true;
                            break_mod.extend(path_mod.iter().cloned());
                        }
                        if cn {
                            has_next = true;
                            iter_mod.extend(path_mod.iter().cloned());
                        }
                    }
                }
                let mut all_exit = true;
                let mut surviving_mods = HashSet::new();

                let mut tb_iter = HashSet::new();
                let (tb_exits, tb_brk, tb_nxt) = collect_backedge_modified_vars_inner(
                    then_branch,
                    mut_fns,
                    consts,
                    &mut tb_iter,
                    break_mod,
                );
                if tb_brk {
                    has_break = true;
                    break_mod.extend(path_mod.iter().cloned());
                }
                if tb_nxt {
                    has_next = true;
                    iter_mod.extend(path_mod.iter().cloned());
                }
                if !tb_exits {
                    all_exit = false;
                    surviving_mods.extend(tb_iter);
                } else {
                    iter_mod.extend(tb_iter);
                }

                for (ec, eb) in elsifs {
                    match ec {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            collect_modified_vars_in_expr_with_muts(e, mut_fns, &mut path_mod);
                            let (cb, cn) = expr_scan_loop_ctrl(e);
                            if cb {
                                has_break = true;
                                break_mod.extend(path_mod.iter().cloned());
                            }
                            if cn {
                                has_next = true;
                                iter_mod.extend(path_mod.iter().cloned());
                            }
                        }
                    }
                    let mut eb_iter = HashSet::new();
                    let (eb_exits, eb_brk, eb_nxt) = collect_backedge_modified_vars_inner(
                        eb,
                        mut_fns,
                        consts,
                        &mut eb_iter,
                        break_mod,
                    );
                    if eb_brk {
                        has_break = true;
                        break_mod.extend(path_mod.iter().cloned());
                    }
                    if eb_nxt {
                        has_next = true;
                        iter_mod.extend(path_mod.iter().cloned());
                    }
                    if !eb_exits {
                        all_exit = false;
                        surviving_mods.extend(eb_iter);
                    } else {
                        iter_mod.extend(eb_iter);
                    }
                }

                if let Some(eb) = else_branch {
                    let mut el_iter = HashSet::new();
                    let (el_exits, el_brk, el_nxt) = collect_backedge_modified_vars_inner(
                        eb,
                        mut_fns,
                        consts,
                        &mut el_iter,
                        break_mod,
                    );
                    if el_brk {
                        has_break = true;
                        break_mod.extend(path_mod.iter().cloned());
                    }
                    if el_nxt {
                        has_next = true;
                        iter_mod.extend(path_mod.iter().cloned());
                    }
                    if !el_exits {
                        all_exit = false;
                        surviving_mods.extend(el_iter);
                    } else {
                        iter_mod.extend(el_iter);
                    }
                } else {
                    all_exit = false;
                }

                if all_exit {
                    return (true, has_break, has_next);
                }
                path_mod.extend(surviving_mods);
            }
            StmtKind::Expr(Expr {
                kind: ExprKind::Match { scrutinee, arms },
                ..
            }) => {
                collect_modified_vars_in_expr_with_muts(scrutinee, mut_fns, &mut path_mod);
                let (sb, sn) = expr_scan_loop_ctrl(scrutinee);
                if sb {
                    has_break = true;
                    break_mod.extend(path_mod.iter().cloned());
                }
                if sn {
                    has_next = true;
                    iter_mod.extend(path_mod.iter().cloned());
                }
                // Soundness: a `match` only exits unconditionally if at least one arm has an
                // irrefutable pattern (otherwise unmatched values fall through!) AND every
                // reachable arm exits.
                let mut all_arms_exit = true;
                let mut has_irrefutable = false;
                let mut surviving_mods = HashSet::new();
                for arm in arms {
                    if pattern_is_irrefutable(&arm.pattern, consts) {
                        has_irrefutable = true;
                    }
                    let mut a_iter = HashSet::new();
                    let (a_exits, a_brk, a_nxt) = collect_backedge_modified_vars_inner(
                        &arm.body,
                        mut_fns,
                        consts,
                        &mut a_iter,
                        break_mod,
                    );
                    if a_brk {
                        has_break = true;
                        break_mod.extend(path_mod.iter().cloned());
                    }
                    if a_nxt {
                        has_next = true;
                        iter_mod.extend(path_mod.iter().cloned());
                    }
                    if !a_exits {
                        all_arms_exit = false;
                        surviving_mods.extend(a_iter);
                    } else {
                        iter_mod.extend(a_iter);
                    }
                    if has_irrefutable {
                        break;
                    }
                }
                if has_irrefutable && all_arms_exit {
                    return (true, has_break, has_next);
                }
                path_mod.extend(surviving_mods);
            }
            _ => {
                collect_modified_vars_in_stmts_with_muts(
                    std::slice::from_ref(stmt),
                    mut_fns,
                    &mut path_mod,
                );
                let (sb, sn) = stmts_scan_loop_ctrl(std::slice::from_ref(stmt));
                if sb {
                    has_break = true;
                    break_mod.extend(path_mod.iter().cloned());
                }
                if sn {
                    has_next = true;
                    iter_mod.extend(path_mod.iter().cloned());
                }
            }
        }
    }
    iter_mod.extend(path_mod);
    (false, has_break, has_next)
}

fn ty_owner_name(ty: &Ty) -> Option<String> {
    match ty.base_ty() {
        Ty::Struct { name, .. } => Some(name.clone()),
        Ty::Enum(name) => Some(name.clone()),
        Ty::Int128 => Some("Int128".to_string()),
        Ty::Int64 => Some("Int64".to_string()),
        Ty::Int32 => Some("Int32".to_string()),
        Ty::Int16 => Some("Int16".to_string()),
        Ty::Int8 => Some("Int8".to_string()),
        Ty::UInt128 => Some("UInt128".to_string()),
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
        Ty::UInt128 => Some((BigInt::zero(), BigInt::from_u128(u128::MAX))),
        Ty::Int128 => Some((BigInt::from_i128(i128::MIN), BigInt::from_i128(i128::MAX))),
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
        VirExpr::StructUpdate { .. }
        | VirExpr::StructLit { .. }
        | VirExpr::Store { .. }
        | VirExpr::Ctor { .. } => true,
        VirExpr::Ite(_, t, el) => is_struct_vir(t) || is_struct_vir(el),
        VirExpr::Let { body, .. } => is_struct_vir(body),
        _ => false,
    }
}

fn pattern_is_irrefutable(
    pat: &Pattern,
    consts: &HashMap<String, (TypeExpr, Expr)>,
) -> bool {
    match pat {
        Pattern::Wildcard => true,
        Pattern::Ident(name) => !consts.contains_key(name),
        Pattern::Tuple(pats) => pats.iter().all(|p| pattern_is_irrefutable(p, consts)),
        Pattern::Or(pats) => pats.iter().any(|p| pattern_is_irrefutable(p, consts)),
        Pattern::Literal(_) | Pattern::Range { .. } | Pattern::Variant { .. } => false,
    }
}

fn collect_pattern_bound_idents(
    pat: &Pattern,
    consts: &HashMap<String, (TypeExpr, Expr)>,
    out: &mut Vec<String>,
) {
    match pat {
        Pattern::Ident(name) => {
            if !consts.contains_key(name) {
                out.push(name.clone());
            }
        }
        Pattern::Tuple(pats) | Pattern::Or(pats) => {
            for p in pats {
                collect_pattern_bound_idents(p, consts, out);
            }
        }
        Pattern::Variant { args, .. } => {
            for p in args {
                collect_pattern_bound_idents(p, consts, out);
            }
        }
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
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

fn body_calls_mutating_self_fn(body: &FnBody, mut_fns: &HashSet<String>) -> bool {
    let mut modified = HashSet::new();
    match body {
        FnBody::Expr(e) => collect_modified_vars_in_expr_with_muts(e, Some(mut_fns), &mut modified),
        FnBody::Block(stmts) => {
            collect_modified_vars_in_stmts_with_muts(stmts, Some(mut_fns), &mut modified)
        }
    }
    modified.contains("self")
}

fn collect_modified_vars_in_stmts(stmts: &[Stmt], out: &mut HashSet<String>) {
    collect_modified_vars_in_stmts_with_muts(stmts, None, out);
}

fn collect_modified_vars_in_stmts_with_muts(
    stmts: &[Stmt],
    mut_fns: Option<&HashSet<String>>,
    out: &mut HashSet<String>,
) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Expr(e) => collect_modified_vars_in_expr_with_muts(e, mut_fns, out),
            StmtKind::TypedLet { name, value, .. } => {
                out.insert(name.clone());
                collect_modified_vars_in_expr_with_muts(value, mut_fns, out);
            }
            StmtKind::Assign { target, value, .. } => {
                collect_modified_vars_in_expr_with_muts(value, mut_fns, out);
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let Some(root) = extract_root_ident(lhs) {
                            out.insert(root);
                        }
                        collect_modified_vars_in_expr_with_muts(lhs, mut_fns, out);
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
                            collect_modified_vars_in_expr_with_muts(lhs, mut_fns, out);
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
                    collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
                }
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    collect_modified_vars_in_expr_with_muts(c, mut_fns, out);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    collect_modified_vars_in_expr_with_muts(c, mut_fns, out);
                }
            }
            StmtKind::While { cond, body, .. } => {
                collect_modified_vars_in_expr_with_muts(cond, mut_fns, out);
                collect_modified_vars_in_stmts_with_muts(body, mut_fns, out);
            }
            StmtKind::For { iter, body, .. } => {
                collect_modified_vars_in_expr_with_muts(iter, mut_fns, out);
                collect_modified_vars_in_stmts_with_muts(body, mut_fns, out);
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                collect_modified_vars_in_stmts_with_muts(body, mut_fns, out);
            }
        }
    }
}

fn collect_modified_vars_in_if_with_muts(
    cond: &IfCond,
    then_branch: &[Stmt],
    elsifs: &[(IfCond, Vec<Stmt>)],
    else_branch: Option<&[Stmt]>,
    mut_fns: Option<&HashSet<String>>,
    out: &mut HashSet<String>,
) {
    match cond {
        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
            collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
        }
    }
    collect_modified_vars_in_stmts_with_muts(then_branch, mut_fns, out);
    for (c, b) in elsifs {
        match c {
            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
            }
        }
        collect_modified_vars_in_stmts_with_muts(b, mut_fns, out);
    }
    if let Some(eb) = else_branch {
        collect_modified_vars_in_stmts_with_muts(eb, mut_fns, out);
    }
}

fn collect_modified_vars_in_expr(expr: &Expr, out: &mut HashSet<String>) {
    collect_modified_vars_in_expr_with_muts(expr, None, out);
}

fn collect_modified_vars_in_expr_with_muts(
    expr: &Expr,
    mut_fns: Option<&HashSet<String>>,
    out: &mut HashSet<String>,
) {
    match &expr.kind {
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => collect_modified_vars_in_if_with_muts(
            cond,
            then_branch,
            elsifs,
            else_branch.as_deref(),
            mut_fns,
            out,
        ),
        ExprKind::Match { scrutinee, arms } => {
            collect_modified_vars_in_expr_with_muts(scrutinee, mut_fns, out);
            for arm in arms {
                collect_modified_vars_in_stmts_with_muts(&arm.body, mut_fns, out);
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            collect_modified_vars_in_expr_with_muts(callee, mut_fns, out);
            if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                if field.ends_with('!') || mut_fns.is_some_and(|mf| mf.contains(field)) {
                    if let Some(root) = extract_root_ident(base) {
                        out.insert(root);
                    }
                }
            } else if let ExprKind::Ident(name) = &callee.kind {
                if name.ends_with('!') || mut_fns.is_some_and(|mf| mf.contains(name)) {
                    out.insert("self".to_string());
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
                collect_modified_vars_in_expr_with_muts(&a.value, mut_fns, out);
            }
            if let Some(b) = block {
                collect_modified_vars_in_stmts_with_muts(&b.body, mut_fns, out);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            collect_modified_vars_in_expr_with_muts(left, mut_fns, out);
            collect_modified_vars_in_expr_with_muts(right, mut_fns, out);
        }
        ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
            collect_modified_vars_in_expr_with_muts(inner, mut_fns, out);
        }
        ExprKind::FieldAccess { base, field, .. } => {
            collect_modified_vars_in_expr_with_muts(base, mut_fns, out);
            if field.ends_with('!') || mut_fns.is_some_and(|mf| mf.contains(field)) {
                if let Some(root) = extract_root_ident(base) {
                    out.insert(root);
                }
            }
        }
        ExprKind::Path { base, .. } => {
            collect_modified_vars_in_expr_with_muts(base, mut_fns, out);
        }
        ExprKind::Ident(name) => {
            if name.ends_with('!') || mut_fns.is_some_and(|mf| mf.contains(name)) {
                out.insert("self".to_string());
            }
        }
        ExprKind::Index { base, index } => {
            collect_modified_vars_in_expr_with_muts(base, mut_fns, out);
            collect_modified_vars_in_expr_with_muts(index, mut_fns, out);
        }
        ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
            for e in elems {
                collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_modified_vars_in_expr_with_muts(base, mut_fns, out);
            for (_, v) in updates {
                collect_modified_vars_in_expr_with_muts(v, mut_fns, out);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                collect_modified_vars_in_expr_with_muts(k, mut_fns, out);
                collect_modified_vars_in_expr_with_muts(v, mut_fns, out);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_modified_vars_in_expr_with_muts(s, mut_fns, out);
            }
            if let Some(e) = end {
                collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            collect_modified_vars_in_expr_with_muts(expr, mut_fns, out);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
                }
                OrFallback::Block(stmts) => {
                    collect_modified_vars_in_stmts_with_muts(stmts, mut_fns, out)
                }
                _ => {}
            }
        }
        ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
            collect_modified_vars_in_stmts_with_muts(body, mut_fns, out);
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                collect_modified_vars_in_stmts_with_muts(&arm.body, mut_fns, out);
            }
            collect_modified_vars_in_stmts_with_muts(fallback, mut_fns, out);
        }
        _ => {}
    }
}

fn stmts_can_return(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match &s.kind {
        StmtKind::Return { .. } => true,
        StmtKind::Break { guard } | StmtKind::Next { guard } => match guard {
            Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => expr_can_return(c),
            None => false,
        },
        StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => expr_can_return(e),
        StmtKind::Assign { target, value, .. } => {
            let target_ret = match target {
                AssignTarget::Expr(e) => expr_can_return(e),
                AssignTarget::Multi(ts) => ts.iter().any(expr_can_return),
                _ => false,
            };
            target_ret || expr_can_return(value)
        }
        StmtKind::While { cond, body, .. } => expr_can_return(cond) || stmts_can_return(body),
        StmtKind::For { iter, body, .. } => expr_can_return(iter) || stmts_can_return(body),
        StmtKind::Defer(body) => stmts_can_return(body),
        _ => false,
    })
}

/// Scan statements (within the current loop scope — NOT descending into nested `while`/`for`
/// loops or `do` blocks, which bind their own `break`/`next`) for `(has_break, has_next)`.
fn stmts_scan_loop_ctrl(stmts: &[Stmt]) -> (bool, bool) {
    let mut brk = false;
    let mut nxt = false;
    for s in stmts {
        let (sb, sn) = match &s.kind {
            StmtKind::Break { guard } => {
                let (_, gn) = match guard {
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => expr_scan_loop_ctrl(c),
                    None => (false, false),
                };
                (true, gn)
            }
            StmtKind::Next { guard } => {
                let (gb, _) = match guard {
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => expr_scan_loop_ctrl(c),
                    None => (false, false),
                };
                (gb, true)
            }
            StmtKind::Return { value, guard } => {
                let (vb, vn) = value
                    .as_ref()
                    .map(expr_scan_loop_ctrl)
                    .unwrap_or((false, false));
                let (gb, gn) = match guard {
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => expr_scan_loop_ctrl(c),
                    None => (false, false),
                };
                (vb || gb, vn || gn)
            }
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => expr_scan_loop_ctrl(e),
            StmtKind::Assign { target, value, .. } => {
                let (mut tb, mut tn) = expr_scan_loop_ctrl(value);
                match target {
                    AssignTarget::Expr(e) => {
                        let (eb, en) = expr_scan_loop_ctrl(e);
                        tb |= eb;
                        tn |= en;
                    }
                    AssignTarget::Multi(ts) => {
                        for t in ts {
                            let (eb, en) = expr_scan_loop_ctrl(t);
                            tb |= eb;
                            tn |= en;
                        }
                    }
                    _ => {}
                }
                (tb, tn)
            }
            // Inner loops bind their own `break`/`next`; only their `iter` expr is evaluated in outer scope.
            StmtKind::While { .. } => (false, false),
            StmtKind::For { iter, .. } => expr_scan_loop_ctrl(iter),
            StmtKind::Defer(body) => stmts_scan_loop_ctrl(body),
            StmtKind::Proof(_) => (false, false),
        };
        brk |= sb;
        nxt |= sn;
        if brk && nxt {
            break;
        }
    }
    (brk, nxt)
}

fn if_cond_scan_loop_ctrl(cond: &IfCond) -> (bool, bool) {
    match cond {
        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => expr_scan_loop_ctrl(e),
    }
}

fn expr_scan_loop_ctrl(expr: &Expr) -> (bool, bool) {
    match &expr.kind {
        ExprKind::OrControl { expr: inner, fallback } => {
            let (mut b, mut n) = expr_scan_loop_ctrl(inner);
            match fallback {
                OrFallback::Break => b = true,
                OrFallback::Next => n = true,
                OrFallback::Return(opt_e) => {
                    if let Some(re) = opt_e {
                        let (rb, rn) = expr_scan_loop_ctrl(re);
                        b |= rb;
                        n |= rn;
                    }
                }
                OrFallback::Expr(fe) => {
                    let (fb, fn_) = expr_scan_loop_ctrl(fe);
                    b |= fb;
                    n |= fn_;
                }
                OrFallback::Block(stmts) => {
                    let (bb, bn) = stmts_scan_loop_ctrl(stmts);
                    b |= bb;
                    n |= bn;
                }
            }
            (b, n)
        }
        ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => expr_scan_loop_ctrl(inner),
        ExprKind::Binary { left, right, .. } => {
            let (lb, ln) = expr_scan_loop_ctrl(left);
            let (rb, rn) = expr_scan_loop_ctrl(right);
            (lb || rb, ln || rn)
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let (mut b, mut n) = if_cond_scan_loop_ctrl(cond);
            let (tb, tn) = stmts_scan_loop_ctrl(then_branch);
            b |= tb;
            n |= tn;
            for (ec, eb) in elsifs {
                let (cb, cn) = if_cond_scan_loop_ctrl(ec);
                let (bb, bn) = stmts_scan_loop_ctrl(eb);
                b |= cb | bb;
                n |= cn | bn;
            }
            if let Some(eb) = else_branch {
                let (bb, bn) = stmts_scan_loop_ctrl(eb);
                b |= bb;
                n |= bn;
            }
            (b, n)
        }
        ExprKind::Match { scrutinee, arms } => {
            let (mut b, mut n) = expr_scan_loop_ctrl(scrutinee);
            for arm in arms {
                let (ab, an) = stmts_scan_loop_ctrl(&arm.body);
                b |= ab;
                n |= an;
            }
            (b, n)
        }
        ExprKind::Call { callee, args, .. } => {
            // Note: do NOT descend into `block` (`do ... end`), which binds its own `break`/`next`.
            let (mut b, mut n) = expr_scan_loop_ctrl(callee);
            for a in args {
                let (ab, an) = expr_scan_loop_ctrl(&a.value);
                b |= ab;
                n |= an;
            }
            (b, n)
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            expr_scan_loop_ctrl(base)
        }
        ExprKind::Index { base, index } => {
            let (bb, bn) = expr_scan_loop_ctrl(base);
            let (ib, in_) = expr_scan_loop_ctrl(index);
            (bb || ib, bn || in_)
        }
        ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
            let (mut b, mut n) = (false, false);
            for el in elems {
                let (eb, en) = expr_scan_loop_ctrl(el);
                b |= eb;
                n |= en;
            }
            (b, n)
        }
        ExprKind::StructUpdate { base, updates } => {
            let (mut b, mut n) = expr_scan_loop_ctrl(base);
            for (_, v) in updates {
                let (vb, vn) = expr_scan_loop_ctrl(v);
                b |= vb;
                n |= vn;
            }
            (b, n)
        }
        ExprKind::MapLit(entries) => {
            let (mut b, mut n) = (false, false);
            for (k, v) in entries {
                let (kb, kn) = expr_scan_loop_ctrl(k);
                let (vb, vn) = expr_scan_loop_ctrl(v);
                b |= kb | vb;
                n |= kn | vn;
            }
            (b, n)
        }
        ExprKind::Range { start, end, .. } => {
            let (sb, sn) = start
                .as_deref()
                .map(expr_scan_loop_ctrl)
                .unwrap_or((false, false));
            let (eb, en) = end
                .as_deref()
                .map(expr_scan_loop_ctrl)
                .unwrap_or((false, false));
            (sb || eb, sn || en)
        }
        ExprKind::InterpolatedString(parts) => {
            let (mut b, mut n) = (false, false);
            for p in parts {
                if let StringPart::Expr(e) = p {
                    let (eb, en) = expr_scan_loop_ctrl(e);
                    b |= eb;
                    n |= en;
                }
            }
            (b, n)
        }
        ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
            stmts_scan_loop_ctrl(body)
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            let (mut b, mut n) = stmts_scan_loop_ctrl(fallback);
            for arm in arms {
                let (ab, an) = stmts_scan_loop_ctrl(&arm.body);
                b |= ab;
                n |= an;
            }
            (b, n)
        }
        _ => (false, false),
    }
}

fn stmts_can_loop_ctrl(stmts: &[Stmt]) -> bool {
    let (b, n) = stmts_scan_loop_ctrl(stmts);
    b || n
}

fn if_cond_can_loop_ctrl(cond: &IfCond) -> bool {
    let (b, n) = if_cond_scan_loop_ctrl(cond);
    b || n
}

fn expr_can_loop_ctrl(expr: &Expr) -> bool {
    let (b, n) = expr_scan_loop_ctrl(expr);
    b || n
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
        ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
            stmts_can_return(body)
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            stmts_can_return(fallback) || arms.iter().any(|a| stmts_can_return(&a.body))
        }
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
