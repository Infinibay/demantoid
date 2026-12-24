use demantoid_ast::*;
use demantoid_typeck::Ty;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IntSuffix {
    None, // unsuffixed i64
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
}

impl IntSuffix {
    fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::I8 => "_i8",
            Self::I16 => "_i16",
            Self::I32 => "_i32",
            Self::I64 => "_i64",
            Self::U8 => "_u8",
            Self::U16 => "_u16",
            Self::U32 => "_u32",
            Self::U64 => "_u64",
        }
    }

    pub(super) fn is_unsigned(self) -> bool {
        matches!(self, Self::U8 | Self::U16 | Self::U32 | Self::U64)
    }

    pub(super) fn bit_width(self) -> u32 {
        match self {
            Self::I8 | Self::U8 => 8,
            Self::I16 | Self::U16 => 16,
            Self::I32 | Self::U32 => 32,
            Self::None | Self::I64 | Self::U64 => 64,
        }
    }

    pub(super) fn from_ty(ty: &Ty) -> Option<Self> {
        match ty.base_ty() {
            Ty::Int64 => Some(Self::None),
            Ty::Int32 => Some(Self::I32),
            Ty::Int16 => Some(Self::I16),
            Ty::Int8 => Some(Self::I8),
            Ty::UInt64 => Some(Self::U64),
            Ty::UInt32 => Some(Self::U32),
            Ty::UInt16 => Some(Self::U16),
            Ty::UInt8 => Some(Self::U8),
            _ => None,
        }
    }

    pub(super) fn from_type_expr(ty: &TypeExpr) -> Option<Self> {
        match &ty.kind {
            TypeKind::Named { path, .. } => match path.last().map(String::as_str).unwrap_or("") {
                "Int" | "Int64" | "I64" => Some(Self::None),
                "Int32" | "I32" => Some(Self::I32),
                "Int16" | "I16" => Some(Self::I16),
                "Int8" | "I8" => Some(Self::I8),
                "UInt" | "UInt64" | "U64" | "Size" | "USize" => Some(Self::U64),
                "UInt32" | "U32" => Some(Self::U32),
                "UInt16" | "U16" => Some(Self::U16),
                "UInt8" | "U8" | "Byte" => Some(Self::U8),
                _ => None,
            },
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IntConst {
    Signed(i64, IntSuffix),
    Unsigned(u64, IntSuffix),
}

impl IntConst {
    pub(super) fn suffix(self) -> IntSuffix {
        match self {
            Self::Signed(_, s) | Self::Unsigned(_, s) => s,
        }
    }

    pub(super) fn is_zero(self) -> bool {
        match self {
            Self::Signed(v, _) => v == 0,
            Self::Unsigned(v, _) => v == 0,
        }
    }

    pub(super) fn is_one(self) -> bool {
        match self {
            Self::Signed(v, _) => v == 1,
            Self::Unsigned(v, _) => v == 1,
        }
    }

    pub(super) fn to_expr(self, span: Span) -> Option<Expr> {
        match self {
            Self::Unsigned(v, suf) => {
                if !fits_unsigned(v, suf) {
                    return None;
                }
                Some(Expr {
                    kind: ExprKind::IntLit(format!("{v}{}", suf.as_str())),
                    span,
                })
            }
            Self::Signed(v, suf) => {
                if !fits_signed_for_lit(v, suf) {
                    return None;
                }
                if v >= 0 {
                    Some(Expr {
                        kind: ExprKind::IntLit(format!("{v}{}", suf.as_str())),
                        span,
                    })
                } else {
                    // CRITICAL: NEVER emit IntLit("-5")! Always wrap positive literal in UnaryOp::Neg.
                    let mag = v.unsigned_abs();
                    Some(Expr {
                        kind: ExprKind::Unary {
                            op: UnaryOp::Neg,
                            expr: Box::new(Expr {
                                kind: ExprKind::IntLit(format!("{mag}{}", suf.as_str())),
                                span,
                            }),
                        },
                        span,
                    })
                }
            }
        }
    }
}

pub(super) fn fits_unsigned(v: u64, suf: IntSuffix) -> bool {
    match suf {
        IntSuffix::U8 => v <= u8::MAX as u64,
        IntSuffix::U16 => v <= u16::MAX as u64,
        IntSuffix::U32 => v <= u32::MAX as u64,
        IntSuffix::U64 => true,
        _ => false,
    }
}

/// Ensures `v` is within `(MIN + 1)..=MAX` for signed width `suf` so `v.unsigned_abs()`
/// never produces an out-of-range positive literal (e.g., never folds `-i64::MIN`).
pub(super) fn fits_signed_for_lit(v: i64, suf: IntSuffix) -> bool {
    match suf {
        IntSuffix::I8 => v > i8::MIN as i64 && v <= i8::MAX as i64,
        IntSuffix::I16 => v > i16::MIN as i64 && v <= i16::MAX as i64,
        IntSuffix::I32 => v > i32::MIN as i64 && v <= i32::MAX as i64,
        IntSuffix::None | IntSuffix::I64 => v > i64::MIN,
        _ => false,
    }
}

pub(super) fn parse_raw_int_lit(raw: &str) -> Option<IntConst> {
    let (body, suf) = if let Some(b) = raw.strip_suffix("_u8") {
        (b, IntSuffix::U8)
    } else if let Some(b) = raw.strip_suffix("_u16") {
        (b, IntSuffix::U16)
    } else if let Some(b) = raw.strip_suffix("_u32") {
        (b, IntSuffix::U32)
    } else if let Some(b) = raw.strip_suffix("_u64") {
        (b, IntSuffix::U64)
    } else if let Some(b) = raw.strip_suffix("_i8") {
        (b, IntSuffix::I8)
    } else if let Some(b) = raw.strip_suffix("_i16") {
        (b, IntSuffix::I16)
    } else if let Some(b) = raw.strip_suffix("_i32") {
        (b, IntSuffix::I32)
    } else if let Some(b) = raw.strip_suffix("_i64") {
        (b, IntSuffix::I64)
    } else {
        (raw, IntSuffix::None)
    };

    let clean: String = body.chars().filter(|&c| c != '_').collect();
    if clean.is_empty() || clean.starts_with('-') {
        return None;
    }

    let parsed_u64 = if let Some(hex) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).ok()?
    } else if let Some(bin) = clean.strip_prefix("0b").or_else(|| clean.strip_prefix("0B")) {
        u64::from_str_radix(bin, 2).ok()?
    } else if let Some(oct) = clean.strip_prefix("0o").or_else(|| clean.strip_prefix("0O")) {
        u64::from_str_radix(oct, 8).ok()?
    } else {
        clean.parse::<u64>().ok()?
    };

    if suf.is_unsigned() {
        if fits_unsigned(parsed_u64, suf) {
            Some(IntConst::Unsigned(parsed_u64, suf))
        } else {
            None
        }
    } else {
        let val = i64::try_from(parsed_u64).ok()?;
        if fits_signed_for_lit(val, suf) {
            Some(IntConst::Signed(val, suf))
        } else {
            None
        }
    }
}

pub(super) fn extract_int_const(expr: &Expr) -> Option<IntConst> {
    match &expr.kind {
        ExprKind::IntLit(raw) => parse_raw_int_lit(raw),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            expr: inner,
        } => {
            if let ExprKind::IntLit(raw) = &inner.kind {
                match parse_raw_int_lit(raw)? {
                    IntConst::Signed(v, suf) => {
                        let neg = v.checked_neg()?;
                        if fits_signed_for_lit(neg, suf) {
                            Some(IntConst::Signed(neg, suf))
                        } else {
                            None
                        }
                    }
                    IntConst::Unsigned(_, _) => None,
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

pub(super) fn common_suffix(a: IntSuffix, b: IntSuffix) -> Option<IntSuffix> {
    if a == b {
        Some(a)
    } else if matches!(
        (a, b),
        (IntSuffix::None, IntSuffix::I64) | (IntSuffix::I64, IntSuffix::None)
    ) {
        Some(IntSuffix::None)
    } else {
        None
    }
}

pub(super) fn eval_int_binop(op: BinOp, left: IntConst, right: IntConst, span: Span) -> Option<Expr> {
    // Allow unsuffixed shift amount on any integer LHS.
    if matches!(op, BinOp::Shl | BinOp::Shr) {
        let shift_amt = match right {
            IntConst::Signed(v, s) if s == IntSuffix::None || s == left.suffix() => {
                if v < 0 {
                    return None;
                }
                v as u64
            }
            IntConst::Unsigned(v, s) if s == left.suffix() => v,
            _ => return None,
        };
        let bits = left.suffix().bit_width() as u64;
        if shift_amt >= bits {
            return None;
        }
        let sh = shift_amt as u32;
        return match left {
            IntConst::Unsigned(l, suf) => {
                let res = match op {
                    BinOp::Shl => {
                        let mask = if bits == 64 {
                            u64::MAX
                        } else {
                            (1u64 << bits) - 1
                        };
                        (l << sh) & mask
                    }
                    BinOp::Shr => l >> sh,
                    _ => unreachable!(),
                };
                IntConst::Unsigned(res, suf).to_expr(span)
            }
            IntConst::Signed(l, suf) => {
                let res = match op {
                    BinOp::Shl => {
                        if suf == IntSuffix::None || suf == IntSuffix::I64 {
                            let shifted = l.wrapping_shl(sh);
                            if shifted == i64::MIN {
                                return None;
                            }
                            shifted
                        } else {
                            return None;
                        }
                    }
                    BinOp::Shr => l >> sh,
                    _ => unreachable!(),
                };
                IntConst::Signed(res, suf).to_expr(span)
            }
        };
    }

    let suf = common_suffix(left.suffix(), right.suffix())?;

    match (left, right) {
        (IntConst::Signed(l, _), IntConst::Signed(r, _)) => match op {
            BinOp::Eq => Some(Expr {
                kind: ExprKind::BoolLit(l == r),
                span,
            }),
            BinOp::Ne => Some(Expr {
                kind: ExprKind::BoolLit(l != r),
                span,
            }),
            BinOp::Lt => Some(Expr {
                kind: ExprKind::BoolLit(l < r),
                span,
            }),
            BinOp::Le => Some(Expr {
                kind: ExprKind::BoolLit(l <= r),
                span,
            }),
            BinOp::Gt => Some(Expr {
                kind: ExprKind::BoolLit(l > r),
                span,
            }),
            BinOp::Ge => Some(Expr {
                kind: ExprKind::BoolLit(l >= r),
                span,
            }),
            BinOp::Add => IntConst::Signed(l.checked_add(r)?, suf).to_expr(span),
            BinOp::Sub => IntConst::Signed(l.checked_sub(r)?, suf).to_expr(span),
            BinOp::Mul => IntConst::Signed(l.checked_mul(r)?, suf).to_expr(span),
            BinOp::Div => {
                if r == 0 || (l == i64::MIN && r == -1) {
                    return None;
                }
                IntConst::Signed(l.checked_div(r)?, suf).to_expr(span)
            }
            BinOp::Rem => {
                if r == 0 || (l == i64::MIN && r == -1) {
                    return None;
                }
                IntConst::Signed(l.checked_rem(r)?, suf).to_expr(span)
            }
            BinOp::BitAnd => IntConst::Signed(l & r, suf).to_expr(span),
            BinOp::BitOr => IntConst::Signed(l | r, suf).to_expr(span),
            BinOp::BitXor => IntConst::Signed(l ^ r, suf).to_expr(span),
            _ => None,
        },
        (IntConst::Unsigned(l, _), IntConst::Unsigned(r, _)) => match op {
            BinOp::Eq => Some(Expr {
                kind: ExprKind::BoolLit(l == r),
                span,
            }),
            BinOp::Ne => Some(Expr {
                kind: ExprKind::BoolLit(l != r),
                span,
            }),
            BinOp::Lt => Some(Expr {
                kind: ExprKind::BoolLit(l < r),
                span,
            }),
            BinOp::Le => Some(Expr {
                kind: ExprKind::BoolLit(l <= r),
                span,
            }),
            BinOp::Gt => Some(Expr {
                kind: ExprKind::BoolLit(l > r),
                span,
            }),
            BinOp::Ge => Some(Expr {
                kind: ExprKind::BoolLit(l >= r),
                span,
            }),
            BinOp::Add => IntConst::Unsigned(l.checked_add(r)?, suf).to_expr(span),
            BinOp::Sub => IntConst::Unsigned(l.checked_sub(r)?, suf).to_expr(span),
            BinOp::Mul => IntConst::Unsigned(l.checked_mul(r)?, suf).to_expr(span),
            BinOp::Div => {
                if r == 0 {
                    return None;
                }
                IntConst::Unsigned(l / r, suf).to_expr(span)
            }
            BinOp::Rem => {
                if r == 0 {
                    return None;
                }
                IntConst::Unsigned(l % r, suf).to_expr(span)
            }
            BinOp::BitAnd => IntConst::Unsigned(l & r, suf).to_expr(span),
            BinOp::BitOr => IntConst::Unsigned(l | r, suf).to_expr(span),
            BinOp::BitXor => IntConst::Unsigned(l ^ r, suf).to_expr(span),
            _ => None,
        },
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ConstValue {
    Int(IntConst),
    Bool(bool),
}

impl ConstValue {
    pub(super) fn to_expr(&self, span: Span) -> Option<Expr> {
        match self {
            Self::Int(ic) => ic.to_expr(span),
            Self::Bool(b) => Some(Expr {
                kind: ExprKind::BoolLit(*b),
                span,
            }),
        }
    }
}
