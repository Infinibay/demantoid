use std::cell::Cell;
use std::collections::HashMap;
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
                let new_body = body.substitute(&inner_subst);
                VirExpr::Let {
                    name: name.clone(),
                    val: Box::new(new_val),
                    body: Box::new(new_body),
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

pub struct VirLowerer<'a> {
    checked: &'a CheckedProgram,
    refinements: HashMap<String, Expr>,
    structs: HashMap<String, StructDecl>,
    fn_summaries: HashMap<String, VirFnSummary>,
    tmp_counter: Cell<usize>,
}

impl<'a> VirLowerer<'a> {
    pub fn new(checked: &'a CheckedProgram) -> Self {
        let mut refinements = HashMap::new();
        let mut structs = HashMap::new();
        for item in checked
            .imported_programs
            .iter()
            .flat_map(|p| p.items.iter())
            .chain(checked.program.items.iter())
        {
            match &item.kind {
                ItemKind::TypeAlias(ta) => {
                    if let Some(pred) = &ta.refinement {
                        refinements.insert(ta.name.clone(), pred.clone());
                    }
                }
                ItemKind::Struct(st) => {
                    structs.insert(st.name.clone(), st.clone());
                }
                _ => {}
            }
        }
        Self {
            checked,
            refinements,
            structs,
            fn_summaries: HashMap::new(),
            tmp_counter: Cell::new(0),
        }
    }

    pub fn lower_module(&mut self, module: &str) -> Result<VirModule, Vec<Diagnostic>> {
        // Pass 1: build summaries for all verified/total functions (imported + local)
        let all_fns: Vec<&FnDecl> = self
            .checked
            .imported_programs
            .iter()
            .flat_map(|p| p.items.iter())
            .chain(self.checked.program.items.iter())
            .filter_map(|item| match &item.kind {
                ItemKind::Fn(f)
                    if (f.modifiers.is_verified || f.modifiers.is_total)
                        && f.modifiers.trusted_reason.is_none() =>
                {
                    Some(f)
                }
                _ => None,
            })
            .collect();

        for f in &all_fns {
            let summary = self.build_fn_summary(f);
            self.fn_summaries.insert(f.name.clone(), summary);
        }

        // Pass 2: collect all proof obligations for local verified/total functions with bodies
        let mut obligations = Vec::new();
        for item in &self.checked.program.items {
            if let ItemKind::Fn(f) = &item.kind {
                if (f.modifiers.is_verified || f.modifiers.is_total)
                    && f.modifiers.trusted_reason.is_none()
                    && f.body.is_some()
                {
                    self.collect_fn_obligations(f, &mut obligations)?;
                }
            }
        }

        Ok(VirModule {
            name: module.to_string(),
            functions: self.fn_summaries.clone(),
            obligations,
        })
    }

    fn fresh_tmp(&self, prefix: &str) -> String {
        let id = self.tmp_counter.get();
        self.tmp_counter.set(id + 1);
        format!("__{prefix}_{id}")
    }

    fn resolve_type_name(&self, ty: &TypeExpr) -> String {
        match &ty.kind {
            TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn vir_type(&self, ty: &TypeExpr) -> VirType {
        let name = self.resolve_type_name(ty);
        match name.as_str() {
            "Bool" => VirType::Bool,
            "Unit" => VirType::Unit,
            _ if self.structs.contains_key(&name) => VirType::Struct(name),
            _ => VirType::Int,
        }
    }

    fn type_bounds_for(&self, var_expr: &VirExpr, ty: &TypeExpr) -> Vec<VirExpr> {
        let raw_name = self.resolve_type_name(ty);
        let mut out = Vec::new();
        match raw_name.as_str() {
            "UInt" | "UInt64" | "Size" | "USize" => {
                out.push(VirExpr::and(
                    VirExpr::le(VirExpr::int(0), var_expr.clone()),
                    VirExpr::le(var_expr.clone(), VirExpr::Int(u64_max())),
                ));
            }
            "Int" | "Int64" => {
                out.push(VirExpr::and(
                    VirExpr::le(VirExpr::Int(i64_min()), var_expr.clone()),
                    VirExpr::le(var_expr.clone(), VirExpr::Int(i64_max())),
                ));
            }
            "UInt32" => {
                out.push(VirExpr::and(
                    VirExpr::le(VirExpr::int(0), var_expr.clone()),
                    VirExpr::le(var_expr.clone(), VirExpr::Int(BigInt::from_u64(u32::MAX as u64))),
                ));
            }
            "Int32" => {
                out.push(VirExpr::and(
                    VirExpr::le(VirExpr::int(i32::MIN as i64), var_expr.clone()),
                    VirExpr::le(var_expr.clone(), VirExpr::int(i32::MAX as i64)),
                ));
            }
            "UInt16" => {
                out.push(VirExpr::and(
                    VirExpr::le(VirExpr::int(0), var_expr.clone()),
                    VirExpr::le(var_expr.clone(), VirExpr::int(u16::MAX as i64)),
                ));
            }
            "Int16" => {
                out.push(VirExpr::and(
                    VirExpr::le(VirExpr::int(i16::MIN as i64), var_expr.clone()),
                    VirExpr::le(var_expr.clone(), VirExpr::int(i16::MAX as i64)),
                ));
            }
            "UInt8" => {
                out.push(VirExpr::and(
                    VirExpr::le(VirExpr::int(0), var_expr.clone()),
                    VirExpr::le(var_expr.clone(), VirExpr::int(255)),
                ));
            }
            "Int8" => {
                out.push(VirExpr::and(
                    VirExpr::le(VirExpr::int(-128), var_expr.clone()),
                    VirExpr::le(var_expr.clone(), VirExpr::int(127)),
                ));
            }
            _ if self.refinements.contains_key(&raw_name) => {
                if let Some(Ty::Refined { base, .. }) = self.checked.type_aliases.get(&raw_name) {
                    match base.as_ref() {
                        Ty::UInt64 => {
                            out.push(VirExpr::and(
                                VirExpr::le(VirExpr::int(0), var_expr.clone()),
                                VirExpr::le(var_expr.clone(), VirExpr::Int(u64_max())),
                            ));
                        }
                        Ty::Int64 => {
                            out.push(VirExpr::and(
                                VirExpr::le(VirExpr::Int(i64_min()), var_expr.clone()),
                                VirExpr::le(var_expr.clone(), VirExpr::Int(i64_max())),
                            ));
                        }
                        _ => {}
                    }
                }
                if let Some(pred) = self.refinements.get(&raw_name) {
                    let pred_vir = self.lower_expr(pred, Some(var_expr), &HashMap::new());
                    out.push(pred_vir);
                }
            }
            _ => {}
        }
        out
    }

    fn build_fn_summary(&self, f: &FnDecl) -> VirFnSummary {
        let mut params = Vec::new();
        let mut mut_params = Vec::new();
        let mut param_refinements = Vec::new();

        for p in &f.params {
            if let Param::Regular { mode, name, ty, .. } = p {
                let vty = self.vir_type(ty);
                params.push((name.clone(), vty));
                if *mode == ParamMode::Mut {
                    mut_params.push(name.clone());
                }
                let raw_name = self.resolve_type_name(ty);
                if let Some(pred) = self.refinements.get(&raw_name) {
                    let pred_vir =
                        self.lower_expr(pred, Some(&VirExpr::Var(name.clone())), &HashMap::new());
                    param_refinements.push(pred_vir);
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
            .map(|c| self.lower_expr(&c.expr, None, &HashMap::new()))
            .collect();

        let ensures: Vec<VirExpr> = f
            .contracts
            .iter()
            .filter(|c| matches!(c.kind, ContractKind::Ensures))
            .map(|c| self.lower_expr(&c.expr, None, &HashMap::new()))
            .collect();

        let pure_body = if mut_params.is_empty() {
            f.body
                .as_ref()
                .map(|b| self.lower_fn_body(b, &mut_params).0)
        } else {
            None
        };

        VirFnSummary {
            name: f.name.clone(),
            params,
            ret_binding,
            ret_ty,
            has_mut_params: !mut_params.is_empty(),
            param_refinements,
            requires,
            ensures,
            pure_body,
        }
    }

    fn collect_fn_obligations(
        &self,
        f: &FnDecl,
        out: &mut Vec<VirObligation>,
    ) -> Result<(), Vec<Diagnostic>> {
        let mut params = Vec::new();
        let mut hyps = Vec::new();
        let mut mut_params = Vec::new();

        for p in &f.params {
            if let Param::Regular { mode, name, ty, .. } = p {
                let vty = self.vir_type(ty);
                params.push((name.clone(), vty));
                if *mode == ParamMode::Mut {
                    mut_params.push(name.clone());
                }
                let var_expr = VirExpr::Var(name.clone());
                hyps.extend(self.type_bounds_for(&var_expr, ty));
            }
        }

        // Collect `requires` clauses
        for c in &f.contracts {
            if matches!(c.kind, ContractKind::Requires) {
                hyps.push(self.lower_expr(&c.expr, None, &HashMap::new()));
            }
        }

        // Collect division safety checks & call-site requires checks inside body
        let mut div_checks: Vec<(VirExpr, VirExpr, Vec<VirExpr>, Span)> = Vec::new();
        let mut call_checks: Vec<(String, Vec<VirExpr>, Vec<VirExpr>, Span)> = Vec::new();
        if let Some(body) = &f.body {
            let empty_env = HashMap::new();
            match body {
                FnBody::Expr(e) => self.collect_body_checks(
                    &f.name,
                    e,
                    &mut Vec::new(),
                    &empty_env,
                    &mut div_checks,
                    &mut call_checks,
                ),
                FnBody::Block(stmts) => self.collect_body_checks_block(
                    &f.name,
                    stmts,
                    &mut Vec::new(),
                    &empty_env,
                    &mut div_checks,
                    &mut call_checks,
                ),
            }
        }

        // 1. Division safety obligations: (rhs != 0) && !(lhs == I64_MIN && rhs == -1)
        for (i, (lhs, rhs, guards, span)) in div_checks.into_iter().enumerate() {
            let mut all_assumptions = hyps.clone();
            all_assumptions.extend(guards);
            let goal = VirExpr::and(
                VirExpr::ne(rhs.clone(), VirExpr::int(0)),
                VirExpr::not(VirExpr::and(
                    VirExpr::eq(lhs, VirExpr::Int(i64_min())),
                    VirExpr::eq(rhs, VirExpr::int(-1)),
                )),
            );
            out.push(VirObligation {
                name: format!("{}_div_safe_{i}", f.name),
                fn_name: f.name.clone(),
                kind: ObligationKind::DivSafe,
                span,
                params: params.clone(),
                assumptions: all_assumptions,
                goal,
            });
        }

        // 2. Call-site requires obligations for calls to verified functions
        let mut call_idx = 0usize;
        for (callee, args, guards, span) in call_checks {
            if let Some(summary) = self.fn_summaries.get(&callee) {
                if summary.params.len() == args.len() {
                    let mut subst = HashMap::new();
                    for ((pname, _), arg_expr) in summary.params.iter().zip(args.iter()) {
                        subst.insert(pname.clone(), arg_expr.clone());
                    }
                    for req in summary
                        .param_refinements
                        .iter()
                        .chain(summary.requires.iter())
                    {
                        let mut all_assumptions = hyps.clone();
                        all_assumptions.extend(guards.clone());
                        let goal = req.substitute(&subst);
                        out.push(VirObligation {
                            name: format!("{}_call_req_{callee}_{call_idx}", f.name),
                            fn_name: f.name.clone(),
                            kind: ObligationKind::CallRequires {
                                callee: callee.clone(),
                            },
                            span,
                            params: params.clone(),
                            assumptions: all_assumptions,
                            goal,
                        });
                        call_idx += 1;
                    }
                }
            }
        }

        // 3. Postcondition (`ensures`) obligations
        let ensures_clauses: Vec<&ContractClause> = f
            .contracts
            .iter()
            .filter(|c| matches!(c.kind, ContractKind::Ensures))
            .collect();

        if !ensures_clauses.is_empty() {
            let ret_binding = f
                .ret
                .as_ref()
                .and_then(|r| r.binding.clone())
                .unwrap_or_else(|| "result".to_string());

            let (vir_body, post_env) = self.lower_fn_body(f.body.as_ref().unwrap(), &mut_params);

            if mut_params.is_empty() {
                for (ei, c) in ensures_clauses.iter().enumerate() {
                    let mut env_map = HashMap::new();
                    env_map.insert(ret_binding.clone(), vir_body.clone());
                    let goal = self.lower_expr(&c.expr, None, &env_map);
                    out.push(VirObligation {
                        name: format!("{}_ensures_{ei}", f.name),
                        fn_name: f.name.clone(),
                        kind: ObligationKind::Ensures,
                        span: c.span,
                        params: params.clone(),
                        assumptions: hyps.clone(),
                        goal,
                    });
                }
            } else {
                // MVS pure functional state transform for `mut` params
                for (ei, c) in ensures_clauses.iter().enumerate() {
                    let goal = self.lower_expr(&c.expr, None, &post_env);
                    out.push(VirObligation {
                        name: format!("{}_ensures_{ei}", f.name),
                        fn_name: f.name.clone(),
                        kind: ObligationKind::Ensures,
                        span: c.span,
                        params: params.clone(),
                        assumptions: hyps.clone(),
                        goal,
                    });
                }
            }
        }

        Ok(())
    }

    fn lower_fn_body(
        &self,
        body: &FnBody,
        mut_params: &[String],
    ) -> (VirExpr, HashMap<String, VirExpr>) {
        let mut post_env: HashMap<String, VirExpr> = HashMap::new();
        for mp in mut_params {
            post_env.insert(mp.clone(), VirExpr::Var(mp.clone()));
        }

        match body {
            FnBody::Expr(e) => (self.lower_expr(e, None, &post_env), post_env),
            FnBody::Block(stmts) => self.lower_stmts(stmts, &post_env, VirExpr::Unit),
        }
    }

    fn lower_stmts(
        &self,
        stmts: &[Stmt],
        env: &HashMap<String, VirExpr>,
        default_val: VirExpr,
    ) -> (VirExpr, HashMap<String, VirExpr>) {
        let Some((first, rest)) = stmts.split_first() else {
            return (default_val, env.clone());
        };
        let is_last = rest.is_empty();
        match &first.kind {
            StmtKind::TypedLet { name, value, .. } => {
                let v = self.lower_expr(value, None, env);
                let mut next_env = env.clone();
                next_env.remove(name);
                let (rest_expr, final_env) = self.lower_stmts(rest, &next_env, default_val);
                (
                    VirExpr::Let {
                        name: name.clone(),
                        val: Box::new(v),
                        body: Box::new(rest_expr),
                    },
                    final_env,
                )
            }
            StmtKind::Assign { target, op, value } => {
                let rhs = self.lower_expr(value, None, env);
                match target {
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(name),
                        ..
                    }) => {
                        let cur = env
                            .get(name)
                            .cloned()
                            .unwrap_or_else(|| VirExpr::Var(name.clone()));
                        let new_val = apply_assign_op(*op, cur, rhs);
                        if env.contains_key(name) {
                            let mut next_env = env.clone();
                            next_env.insert(name.clone(), new_val);
                            self.lower_stmts(rest, &next_env, default_val)
                        } else {
                            let (rest_expr, final_env) = self.lower_stmts(rest, env, default_val);
                            (
                                VirExpr::Let {
                                    name: name.clone(),
                                    val: Box::new(new_val),
                                    body: Box::new(rest_expr),
                                },
                                final_env,
                            )
                        }
                    }
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::FieldAccess { base, field, .. },
                        ..
                    }) => {
                        let mut next_env = env.clone();
                        if let ExprKind::Ident(var) = &base.kind {
                            let cur = next_env
                                .get(var)
                                .cloned()
                                .unwrap_or_else(|| VirExpr::Var(var.clone()));
                            let cur_field = VirExpr::Field {
                                base: Box::new(cur.clone()),
                                field: field.clone(),
                            };
                            let new_field = apply_assign_op(*op, cur_field, rhs);
                            next_env.insert(
                                var.clone(),
                                VirExpr::StructUpdate {
                                    base: Box::new(cur),
                                    updates: vec![(field.clone(), new_field)],
                                },
                            );
                        }
                        self.lower_stmts(rest, &next_env, default_val)
                    }
                    AssignTarget::StructFields(fields) => {
                        let mut next_env = env.clone();
                        for (_, local_name) in fields {
                            next_env.remove(local_name);
                        }
                        let (rest_expr, final_env) = self.lower_stmts(rest, &next_env, default_val);
                        if matches!(rhs, VirExpr::Var(_)) || fields.len() <= 1 {
                            let mut full = rest_expr;
                            for (field_name, local_name) in fields.iter().rev() {
                                full = VirExpr::Let {
                                    name: local_name.clone(),
                                    val: Box::new(VirExpr::Field {
                                        base: Box::new(rhs.clone()),
                                        field: field_name.clone(),
                                    }),
                                    body: Box::new(full),
                                };
                            }
                            (full, final_env)
                        } else {
                            let tmp = self.fresh_tmp("scrut");
                            let mut full = rest_expr;
                            for (field_name, local_name) in fields.iter().rev() {
                                full = VirExpr::Let {
                                    name: local_name.clone(),
                                    val: Box::new(VirExpr::Field {
                                        base: Box::new(VirExpr::Var(tmp.clone())),
                                        field: field_name.clone(),
                                    }),
                                    body: Box::new(full),
                                };
                            }
                            (
                                VirExpr::Let {
                                    name: tmp,
                                    val: Box::new(rhs),
                                    body: Box::new(full),
                                },
                                final_env,
                            )
                        }
                    }
                    _ => self.lower_stmts(rest, env, default_val),
                }
            }
            StmtKind::Return { value, guard } => {
                let ret_val = match value {
                    Some(e) => self.lower_expr(e, None, env),
                    None => default_val.clone(),
                };
                match guard {
                    None => (ret_val, env.clone()),
                    Some(g) => {
                        let cond_vir = match g {
                            PostfixGuard::If(c) => self.lower_expr(c, None, env),
                            PostfixGuard::Unless(c) => VirExpr::not(self.lower_expr(c, None, env)),
                        };
                        let (rest_expr, rest_env) = self.lower_stmts(rest, env, default_val);
                        let expr = VirExpr::ite(cond_vir.clone(), ret_val, rest_expr);
                        let mut merged_env = env.clone();
                        for (k, before_val) in env {
                            if let Some(after_val) = rest_env.get(k) {
                                if after_val != before_val {
                                    merged_env.insert(
                                        k.clone(),
                                        VirExpr::ite(
                                            cond_vir.clone(),
                                            before_val.clone(),
                                            after_val.clone(),
                                        ),
                                    );
                                }
                            }
                        }
                        (expr, merged_env)
                    }
                }
            }
            StmtKind::Expr(e) if is_last => (self.lower_expr(e, None, env), env.clone()),
            _ => self.lower_stmts(rest, env, default_val),
        }
    }

    fn collect_body_checks(
        &self,
        cur_fn: &str,
        expr: &Expr,
        guards: &mut Vec<VirExpr>,
        env: &HashMap<String, VirExpr>,
        div_out: &mut Vec<(VirExpr, VirExpr, Vec<VirExpr>, Span)>,
        call_out: &mut Vec<(String, Vec<VirExpr>, Vec<VirExpr>, Span)>,
    ) {
        match &expr.kind {
            ExprKind::Binary { op, left, right } => {
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    let l = self.lower_expr(left, None, env);
                    let r = self.lower_expr(right, None, env);
                    div_out.push((l, r, guards.clone(), expr.span));
                }
                self.collect_body_checks(cur_fn, left, guards, env, div_out, call_out);
                self.collect_body_checks(cur_fn, right, guards, env, div_out, call_out);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let saved_len = guards.len();
                match cond.as_ref() {
                    IfCond::Expr(ce) => {
                        self.collect_body_checks(cur_fn, ce, guards, env, div_out, call_out);
                        let g = self.lower_expr(ce, None, env);
                        guards.push(g.clone());
                        self.collect_body_checks_block(
                            cur_fn,
                            then_branch,
                            guards,
                            env,
                            div_out,
                            call_out,
                        );
                        guards.pop();
                        guards.push(VirExpr::not(g));
                    }
                    IfCond::Binding { value, .. } => {
                        self.collect_body_checks(cur_fn, value, guards, env, div_out, call_out);
                        self.collect_body_checks_block(
                            cur_fn,
                            then_branch,
                            guards,
                            env,
                            div_out,
                            call_out,
                        );
                    }
                }
                for (ec, eb) in elsifs {
                    match ec {
                        IfCond::Expr(ce) => {
                            self.collect_body_checks(cur_fn, ce, guards, env, div_out, call_out);
                            let g = self.lower_expr(ce, None, env);
                            guards.push(g.clone());
                            self.collect_body_checks_block(
                                cur_fn, eb, guards, env, div_out, call_out,
                            );
                            guards.pop();
                            guards.push(VirExpr::not(g));
                        }
                        IfCond::Binding { value, .. } => {
                            self.collect_body_checks(cur_fn, value, guards, env, div_out, call_out);
                            self.collect_body_checks_block(
                                cur_fn, eb, guards, env, div_out, call_out,
                            );
                        }
                    }
                }
                if let Some(eb) = else_branch {
                    self.collect_body_checks_block(cur_fn, eb, guards, env, div_out, call_out);
                }
                guards.truncate(saved_len);
            }
            ExprKind::Match { scrutinee, arms } => {
                self.collect_body_checks(cur_fn, scrutinee, guards, env, div_out, call_out);
                let scrut_vir = self.lower_expr(scrutinee, None, env);
                let saved_len = guards.len();
                for arm in arms {
                    match &arm.pattern {
                        Pattern::Wildcard => {
                            self.collect_body_checks_block(
                                cur_fn, &arm.body, guards, env, div_out, call_out,
                            );
                            break;
                        }
                        Pattern::Ident(name) => {
                            let mut arm_env = env.clone();
                            arm_env.insert(name.clone(), scrut_vir.clone());
                            self.collect_body_checks_block(
                                cur_fn, &arm.body, guards, &arm_env, div_out, call_out,
                            );
                            break;
                        }
                        pat => {
                            self.collect_pattern_checks(cur_fn, pat, guards, env, div_out, call_out);
                            if let Some(cond) = self.pattern_match_cond(&scrut_vir, pat, None, env)
                            {
                                guards.push(cond.clone());
                                self.collect_body_checks_block(
                                    cur_fn, &arm.body, guards, env, div_out, call_out,
                                );
                                guards.pop();
                                guards.push(VirExpr::not(cond));
                            } else {
                                self.collect_body_checks_block(
                                    cur_fn, &arm.body, guards, env, div_out, call_out,
                                );
                            }
                        }
                    }
                }
                guards.truncate(saved_len);
            }
            ExprKind::Unary { expr: inner, .. } => {
                self.collect_body_checks(cur_fn, inner, guards, env, div_out, call_out);
            }
            ExprKind::Call { callee, args, .. } => {
                self.collect_body_checks(cur_fn, callee, guards, env, div_out, call_out);
                for a in args {
                    self.collect_body_checks(cur_fn, &a.value, guards, env, div_out, call_out);
                }
                // Check `.trunc_div(rhs)` safety
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "trunc_div" && args.len() == 1 {
                        let l = self.lower_expr(base, None, env);
                        let r = self.lower_expr(&args[0].value, None, env);
                        div_out.push((l, r, guards.clone(), expr.span));
                    }
                }
                // Check call-site `requires` for verified callees
                if let Some(callee_name) = self.resolve_verified_callee(callee) {
                    if callee_name != cur_fn {
                        let lowered_args: Vec<VirExpr> = args
                            .iter()
                            .map(|a| self.lower_expr(&a.value, None, env))
                            .collect();
                        call_out.push((callee_name, lowered_args, guards.clone(), expr.span));
                    }
                }
            }
            ExprKind::FieldAccess { base, .. } => {
                self.collect_body_checks(cur_fn, base, guards, env, div_out, call_out);
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.collect_body_checks(cur_fn, s, guards, env, div_out, call_out);
                }
                if let Some(e) = end {
                    self.collect_body_checks(cur_fn, e, guards, env, div_out, call_out);
                }
            }
            ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
                for e in elems {
                    self.collect_body_checks(cur_fn, e, guards, env, div_out, call_out);
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                self.collect_body_checks(cur_fn, base, guards, env, div_out, call_out);
                for (_, v) in updates {
                    self.collect_body_checks(cur_fn, v, guards, env, div_out, call_out);
                }
            }
            ExprKind::MapLit(entries) => {
                for (k, v) in entries {
                    self.collect_body_checks(cur_fn, k, guards, env, div_out, call_out);
                    self.collect_body_checks(cur_fn, v, guards, env, div_out, call_out);
                }
            }
            ExprKind::Spread(inner) => {
                self.collect_body_checks(cur_fn, inner, guards, env, div_out, call_out);
            }
            _ => {}
        }
    }

    fn resolve_verified_callee(&self, callee: &Expr) -> Option<String> {
        match &callee.kind {
            ExprKind::Ident(name) if name != "old" && self.fn_summaries.contains_key(name) => {
                Some(name.clone())
            }
            ExprKind::FieldAccess { field, .. } if self.fn_summaries.contains_key(field) => {
                Some(field.clone())
            }
            _ => None,
        }
    }

    fn collect_pattern_checks(
        &self,
        cur_fn: &str,
        pat: &Pattern,
        guards: &mut Vec<VirExpr>,
        env: &HashMap<String, VirExpr>,
        div_out: &mut Vec<(VirExpr, VirExpr, Vec<VirExpr>, Span)>,
        call_out: &mut Vec<(String, Vec<VirExpr>, Vec<VirExpr>, Span)>,
    ) {
        match pat {
            Pattern::Literal(e) => {
                self.collect_body_checks(cur_fn, e, guards, env, div_out, call_out)
            }
            Pattern::Range { start, end, .. } => {
                self.collect_body_checks(cur_fn, start, guards, env, div_out, call_out);
                self.collect_body_checks(cur_fn, end, guards, env, div_out, call_out);
            }
            Pattern::Or(pats) => {
                for p in pats {
                    self.collect_pattern_checks(cur_fn, p, guards, env, div_out, call_out);
                }
            }
            _ => {}
        }
    }

    fn collect_body_checks_block(
        &self,
        cur_fn: &str,
        stmts: &[Stmt],
        guards: &mut Vec<VirExpr>,
        env: &HashMap<String, VirExpr>,
        div_out: &mut Vec<(VirExpr, VirExpr, Vec<VirExpr>, Span)>,
        call_out: &mut Vec<(String, Vec<VirExpr>, Vec<VirExpr>, Span)>,
    ) {
        let saved_len = guards.len();
        let mut local_env = env.clone();
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Expr(e) => {
                    self.collect_body_checks(cur_fn, e, guards, &local_env, div_out, call_out);
                }
                StmtKind::TypedLet { name, value, .. } => {
                    self.collect_body_checks(cur_fn, value, guards, &local_env, div_out, call_out);
                    let v = self.lower_expr(value, None, &local_env);
                    local_env.insert(name.clone(), v);
                }
                StmtKind::Assign { target, op, value } => {
                    self.collect_body_checks(cur_fn, value, guards, &local_env, div_out, call_out);
                    let rhs = self.lower_expr(value, None, &local_env);
                    match target {
                        AssignTarget::Expr(Expr {
                            kind: ExprKind::Ident(name),
                            ..
                        }) => {
                            let cur = local_env
                                .get(name)
                                .cloned()
                                .unwrap_or_else(|| VirExpr::Var(name.clone()));
                            if matches!(op, AssignOp::DivAssign) {
                                div_out.push((cur.clone(), rhs.clone(), guards.clone(), stmt.span));
                            }
                            let new_val = apply_assign_op(*op, cur, rhs);
                            local_env.insert(name.clone(), new_val);
                        }
                        AssignTarget::Expr(Expr {
                            kind: ExprKind::FieldAccess { base, field, .. },
                            ..
                        }) => {
                            if let ExprKind::Ident(var) = &base.kind {
                                let cur = local_env
                                    .get(var)
                                    .cloned()
                                    .unwrap_or_else(|| VirExpr::Var(var.clone()));
                                let cur_field = VirExpr::Field {
                                    base: Box::new(cur.clone()),
                                    field: field.clone(),
                                };
                                if matches!(op, AssignOp::DivAssign) {
                                    div_out.push((
                                        cur_field.clone(),
                                        rhs.clone(),
                                        guards.clone(),
                                        stmt.span,
                                    ));
                                }
                                let new_field = apply_assign_op(*op, cur_field, rhs);
                                local_env.insert(
                                    var.clone(),
                                    VirExpr::StructUpdate {
                                        base: Box::new(cur),
                                        updates: vec![(field.clone(), new_field)],
                                    },
                                );
                            }
                        }
                        AssignTarget::StructFields(fields) => {
                            for (field_name, local_name) in fields {
                                local_env.insert(
                                    local_name.clone(),
                                    VirExpr::Field {
                                        base: Box::new(rhs.clone()),
                                        field: field_name.clone(),
                                    },
                                );
                            }
                        }
                        _ => {}
                    }
                }
                StmtKind::Return { value, guard } => match guard {
                    None => {
                        if let Some(e) = value {
                            self.collect_body_checks(
                                cur_fn, e, guards, &local_env, div_out, call_out,
                            );
                        }
                        break;
                    }
                    Some(PostfixGuard::If(cond)) => {
                        self.collect_body_checks(
                            cur_fn, cond, guards, &local_env, div_out, call_out,
                        );
                        let g = self.lower_expr(cond, None, &local_env);
                        if let Some(e) = value {
                            guards.push(g.clone());
                            self.collect_body_checks(
                                cur_fn, e, guards, &local_env, div_out, call_out,
                            );
                            guards.pop();
                        }
                        guards.push(VirExpr::not(g));
                    }
                    Some(PostfixGuard::Unless(cond)) => {
                        self.collect_body_checks(
                            cur_fn, cond, guards, &local_env, div_out, call_out,
                        );
                        let g = self.lower_expr(cond, None, &local_env);
                        if let Some(e) = value {
                            guards.push(VirExpr::not(g.clone()));
                            self.collect_body_checks(
                                cur_fn, e, guards, &local_env, div_out, call_out,
                            );
                            guards.pop();
                        }
                        guards.push(g);
                    }
                },
                StmtKind::For { iter, body, .. } => {
                    self.collect_body_checks(cur_fn, iter, guards, &local_env, div_out, call_out);
                    self.collect_body_checks_block(
                        cur_fn, body, guards, &local_env, div_out, call_out,
                    );
                }
                _ => {}
            }
        }
        guards.truncate(saved_len);
    }

    fn lower_expr(
        &self,
        expr: &Expr,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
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
                } else {
                    VirExpr::Var(name.clone())
                }
            }
            ExprKind::Path { base, member } => {
                if let ExprKind::Ident(b) = &base.kind {
                    match (b.as_str(), member.as_str()) {
                        ("Int64" | "Int", "MIN") => return VirExpr::Int(i64_min()),
                        ("Int64" | "Int", "MAX") => return VirExpr::Int(i64_max()),
                        ("UInt64" | "UInt", "MAX") => return VirExpr::Int(u64_max()),
                        ("UInt64" | "UInt", "MIN") => return VirExpr::int(0),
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
                    base: Box::new(self.lower_expr(base, self_replacement, env)),
                    field: member.clone(),
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if field == "to_int" {
                    return self.lower_expr(base, self_replacement, env);
                }
                VirExpr::Field {
                    base: Box::new(self.lower_expr(base, self_replacement, env)),
                    field: field.clone(),
                }
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::Ident(name) = &callee.kind {
                    if name == "old" && args.len() == 1 {
                        return self.lower_expr(&args[0].value, self_replacement, &HashMap::new());
                    }
                    let lowered_args = args
                        .iter()
                        .map(|a| self.lower_expr(&a.value, self_replacement, env))
                        .collect();
                    return VirExpr::FnCall {
                        name: name.clone(),
                        args: lowered_args,
                    };
                }
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "trunc_div" && args.len() == 1 {
                        let l = self.lower_expr(base, self_replacement, env);
                        let r = self.lower_expr(&args[0].value, self_replacement, env);
                        return VirExpr::tdiv(l, r);
                    }
                    if self.fn_summaries.contains_key(field) {
                        let lowered_args = args
                            .iter()
                            .map(|a| self.lower_expr(&a.value, self_replacement, env))
                            .collect();
                        return VirExpr::FnCall {
                            name: field.clone(),
                            args: lowered_args,
                        };
                    }
                }
                VirExpr::Opaque(self.fresh_tmp("call"))
            }
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Not => VirExpr::not(self.lower_expr(inner, self_replacement, env)),
                UnaryOp::Neg => {
                    VirExpr::Neg(Box::new(self.lower_expr(inner, self_replacement, env)))
                }
                _ => self.lower_expr(inner, self_replacement, env),
            },
            ExprKind::Binary { op, left, right } => {
                if matches!(op, BinOp::In) {
                    return self.lower_in_expr(left, right, self_replacement, env);
                }
                let l = self.lower_expr(left, self_replacement, env);
                let r = self.lower_expr(right, self_replacement, env);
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
            } => self.lower_if_chain(
                cond,
                then_branch,
                elsifs,
                else_branch.as_deref(),
                self_replacement,
                env,
            ),
            ExprKind::Match { scrutinee, arms } => {
                self.lower_match(scrutinee, arms, self_replacement, env)
            }
            ExprKind::StructUpdate { base, updates } => {
                let b = self.lower_expr(base, self_replacement, env);
                if updates.is_empty() {
                    b
                } else {
                    let ups = updates
                        .iter()
                        .map(|(fname, fval)| {
                            (fname.clone(), self.lower_expr(fval, self_replacement, env))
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
    ) -> VirExpr {
        let l = self.lower_expr(left, self_replacement, env);
        match &right.kind {
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => match (start.as_deref(), end.as_deref()) {
                (Some(s), Some(e)) => {
                    let sv = self.lower_expr(s, self_replacement, env);
                    let ev = self.lower_expr(e, self_replacement, env);
                    let hi = if *inclusive {
                        VirExpr::le(l.clone(), ev)
                    } else {
                        VirExpr::lt(l.clone(), ev)
                    };
                    VirExpr::and(VirExpr::le(sv, l), hi)
                }
                (Some(s), None) => VirExpr::le(self.lower_expr(s, self_replacement, env), l),
                (None, Some(e)) => {
                    let ev = self.lower_expr(e, self_replacement, env);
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
                        VirExpr::eq(l.clone(), self.lower_expr(el, self_replacement, env))
                    });
                    let first = iter.next().unwrap();
                    iter.fold(first, VirExpr::or)
                }
            }
            _ => VirExpr::Bool(false),
        }
    }

    fn pattern_match_cond(
        &self,
        scrut: &VirExpr,
        pat: &Pattern,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
    ) -> Option<VirExpr> {
        match pat {
            Pattern::Literal(lit_expr) => {
                let lit_v = self.lower_expr(lit_expr, self_replacement, env);
                Some(VirExpr::eq(scrut.clone(), lit_v))
            }
            Pattern::Range {
                start,
                end,
                inclusive,
            } => {
                let sv = self.lower_expr(start, self_replacement, env);
                let ev = self.lower_expr(end, self_replacement, env);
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
                    match self.pattern_match_cond(scrut, p, self_replacement, env) {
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

    fn lower_match(
        &self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
    ) -> VirExpr {
        if arms.is_empty() {
            return VirExpr::Unit;
        }
        let scrut_v = self.lower_expr(scrutinee, self_replacement, env);
        if matches!(scrut_v, VirExpr::Var(_)) {
            self.lower_match_arms(&scrut_v, arms, self_replacement, env, false, false)
        } else {
            let tmp = self.fresh_tmp("scrut");
            let body = self.lower_match_arms(
                &VirExpr::Var(tmp.clone()),
                arms,
                self_replacement,
                env,
                false,
                false,
            );
            VirExpr::Let {
                name: tmp,
                val: Box::new(scrut_v),
                body: Box::new(body),
            }
        }
    }

    fn lower_match_arms(
        &self,
        scrut: &VirExpr,
        arms: &[MatchArm],
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        seen_bool_true: bool,
        seen_bool_false: bool,
    ) -> VirExpr {
        let Some((first, rest)) = arms.split_first() else {
            return VirExpr::Opaque(self.fresh_tmp("unmatched"));
        };
        match &first.pattern {
            Pattern::Wildcard => self.lower_branch_expr(&first.body, self_replacement, env),
            Pattern::Ident(name) => {
                let mut arm_env = env.clone();
                arm_env.remove(name);
                let body = self.lower_branch_expr(&first.body, self_replacement, &arm_env);
                VirExpr::Let {
                    name: name.clone(),
                    val: Box::new(scrut.clone()),
                    body: Box::new(body),
                }
            }
            Pattern::Literal(lit_expr) => {
                let is_true = matches!(lit_expr.kind, ExprKind::BoolLit(true));
                let is_false = matches!(lit_expr.kind, ExprKind::BoolLit(false));
                if (is_true && seen_bool_false) || (is_false && seen_bool_true) {
                    return self.lower_branch_expr(&first.body, self_replacement, env);
                }
                let lit_v = self.lower_expr(lit_expr, self_replacement, env);
                let cond = VirExpr::eq(scrut.clone(), lit_v);
                let then_v = self.lower_branch_expr(&first.body, self_replacement, env);
                let else_v = self.lower_match_arms(
                    scrut,
                    rest,
                    self_replacement,
                    env,
                    seen_bool_true || is_true,
                    seen_bool_false || is_false,
                );
                VirExpr::ite(cond, then_v, else_v)
            }
            pat @ (Pattern::Or(_) | Pattern::Range { .. }) => {
                let then_v = self.lower_branch_expr(&first.body, self_replacement, env);
                if let Some(cond) = self.pattern_match_cond(scrut, pat, self_replacement, env) {
                    let else_v = self.lower_match_arms(
                        scrut,
                        rest,
                        self_replacement,
                        env,
                        seen_bool_true,
                        seen_bool_false,
                    );
                    VirExpr::ite(cond, then_v, else_v)
                } else {
                    then_v
                }
            }
            _ => self.lower_branch_expr(&first.body, self_replacement, env),
        }
    }

    fn lower_branch_expr(
        &self,
        stmts: &[Stmt],
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
    ) -> VirExpr {
        let Some((first, rest)) = stmts.split_first() else {
            return VirExpr::Unit;
        };
        let is_last = rest.is_empty();
        match &first.kind {
            StmtKind::TypedLet { name, value, .. } => {
                let v = self.lower_expr(value, self_replacement, env);
                let mut next_env = env.clone();
                next_env.remove(name);
                let body = self.lower_branch_expr(rest, self_replacement, &next_env);
                VirExpr::Let {
                    name: name.clone(),
                    val: Box::new(v),
                    body: Box::new(body),
                }
            }
            StmtKind::Assign {
                target:
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(name),
                        ..
                    }),
                op,
                value,
            } => {
                let rhs = self.lower_expr(value, self_replacement, env);
                let cur = env
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| VirExpr::Var(name.clone()));
                let new_val = apply_assign_op(*op, cur, rhs);
                let mut next_env = env.clone();
                next_env.remove(name);
                let body = self.lower_branch_expr(rest, self_replacement, &next_env);
                VirExpr::Let {
                    name: name.clone(),
                    val: Box::new(new_val),
                    body: Box::new(body),
                }
            }
            StmtKind::Assign {
                target: AssignTarget::StructFields(fields),
                value,
                ..
            } => {
                let rhs = self.lower_expr(value, self_replacement, env);
                let mut next_env = env.clone();
                for (_, local_name) in fields {
                    next_env.remove(local_name);
                }
                let body = self.lower_branch_expr(rest, self_replacement, &next_env);
                if matches!(rhs, VirExpr::Var(_)) || fields.len() <= 1 {
                    let mut full = body;
                    for (field_name, local_name) in fields.iter().rev() {
                        full = VirExpr::Let {
                            name: local_name.clone(),
                            val: Box::new(VirExpr::Field {
                                base: Box::new(rhs.clone()),
                                field: field_name.clone(),
                            }),
                            body: Box::new(full),
                        };
                    }
                    full
                } else {
                    let tmp = self.fresh_tmp("scrut");
                    let mut full = body;
                    for (field_name, local_name) in fields.iter().rev() {
                        full = VirExpr::Let {
                            name: local_name.clone(),
                            val: Box::new(VirExpr::Field {
                                base: Box::new(VirExpr::Var(tmp.clone())),
                                field: field_name.clone(),
                            }),
                            body: Box::new(full),
                        };
                    }
                    VirExpr::Let {
                        name: tmp,
                        val: Box::new(rhs),
                        body: Box::new(full),
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                let ret_val = match value {
                    Some(e) => self.lower_expr(e, self_replacement, env),
                    None => VirExpr::Unit,
                };
                match guard {
                    None => ret_val,
                    Some(PostfixGuard::If(cond)) => {
                        let c = self.lower_expr(cond, self_replacement, env);
                        let rest_val = self.lower_branch_expr(rest, self_replacement, env);
                        VirExpr::ite(c, ret_val, rest_val)
                    }
                    Some(PostfixGuard::Unless(cond)) => {
                        let c = self.lower_expr(cond, self_replacement, env);
                        let rest_val = self.lower_branch_expr(rest, self_replacement, env);
                        VirExpr::ite(VirExpr::not(c), ret_val, rest_val)
                    }
                }
            }
            StmtKind::Expr(e) if is_last => self.lower_expr(e, self_replacement, env),
            _ => self.lower_branch_expr(rest, self_replacement, env),
        }
    }

    fn lower_if_chain(
        &self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
    ) -> VirExpr {
        let c_v = match cond {
            IfCond::Expr(e) => self.lower_expr(e, self_replacement, env),
            IfCond::Binding { value, .. } => self.lower_expr(value, self_replacement, env),
        };
        let t_v = self.lower_branch_expr(then_branch, self_replacement, env);
        let e_v = if let Some(((next_cond, next_then), rest)) = elsifs.split_first() {
            self.lower_if_chain(
                next_cond,
                next_then,
                rest,
                else_branch,
                self_replacement,
                env,
            )
        } else if let Some(eb) = else_branch {
            self.lower_branch_expr(eb, self_replacement, env)
        } else {
            VirExpr::Unit
        };
        VirExpr::ite(c_v, t_v, e_v)
    }
}

fn apply_assign_op(op: AssignOp, cur: VirExpr, rhs: VirExpr) -> VirExpr {
    match op {
        AssignOp::Assign | AssignOp::CoalesceAssign => rhs,
        AssignOp::AddAssign => VirExpr::add(cur, rhs),
        AssignOp::SubAssign => VirExpr::sub(cur, rhs),
        AssignOp::MulAssign => VirExpr::mul(cur, rhs),
        AssignOp::DivAssign => VirExpr::tdiv(cur, rhs),
    }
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
