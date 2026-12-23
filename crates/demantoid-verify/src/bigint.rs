use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Mul, Neg, Sub};

/// Arbitrary-precision signed integer using base-2^32 little-endian limbs.
/// Zero is canonically represented with `sign == 0` and `limbs.is_empty()`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct BigInt {
    sign: i8,        // -1, 0, or 1
    limbs: Vec<u32>, // little-endian magnitude; no trailing zero limbs
}

impl BigInt {
    #[inline]
    pub fn zero() -> Self {
        Self {
            sign: 0,
            limbs: Vec::new(),
        }
    }

    #[inline]
    pub fn one() -> Self {
        Self {
            sign: 1,
            limbs: vec![1],
        }
    }

    #[inline]
    pub fn from_i64(v: i64) -> Self {
        Self::from_i128(v as i128)
    }

    #[inline]
    pub fn from_u64(v: u64) -> Self {
        Self::from_u128(v as u128)
    }

    pub fn from_i128(v: i128) -> Self {
        if v == 0 {
            return Self::zero();
        }
        let sign = if v < 0 { -1 } else { 1 };
        let mag = v.unsigned_abs();
        let mut res = Self::from_u128(mag);
        res.sign = sign;
        res
    }

    pub fn from_u128(mut v: u128) -> Self {
        if v == 0 {
            return Self::zero();
        }
        let mut limbs = Vec::new();
        while v > 0 {
            limbs.push((v & 0xFFFF_FFFF) as u32);
            v >>= 32;
        }
        Self { sign: 1, limbs }
    }

    pub fn parse_radix(s: &str, radix: u32) -> Option<Self> {
        if !(2..=36).contains(&radix) {
            return None;
        }
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        let (neg, digits) = if let Some(rest) = s.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = s.strip_prefix('+') {
            (false, rest)
        } else {
            (false, s)
        };
        if digits.is_empty() {
            return None;
        }
        let base = BigInt::from_u64(radix as u64);
        let mut acc = BigInt::zero();
        for ch in digits.chars() {
            let d = ch.to_digit(radix)?;
            acc = &acc * &base + BigInt::from_u64(d as u64);
        }
        if neg && !acc.is_zero() {
            acc.sign = -1;
        }
        Some(acc)
    }

    #[inline]
    pub fn is_zero(&self) -> bool {
        self.sign == 0
    }

    #[inline]
    pub fn is_neg(&self) -> bool {
        self.sign < 0
    }

    #[inline]
    pub fn is_pos(&self) -> bool {
        self.sign > 0
    }

    #[inline]
    pub fn is_one(&self) -> bool {
        self.sign == 1 && self.limbs.len() == 1 && self.limbs[0] == 1
    }

    #[inline]
    pub fn abs(&self) -> Self {
        if self.sign < 0 {
            Self {
                sign: 1,
                limbs: self.limbs.clone(),
            }
        } else {
            self.clone()
        }
    }

    pub fn to_i128(&self) -> Option<i128> {
        if self.is_zero() {
            return Some(0);
        }
        if self.limbs.len() > 4 {
            return None;
        }
        let mut mag: u128 = 0;
        for &limb in self.limbs.iter().rev() {
            mag = (mag << 32) | (limb as u128);
        }
        if self.sign > 0 {
            i128::try_from(mag).ok()
        } else if mag == (i128::MAX as u128) + 1 {
            Some(i128::MIN)
        } else {
            i128::try_from(mag).ok().map(|x| -x)
        }
    }

    pub fn to_u64(&self) -> Option<u64> {
        if self.sign < 0 {
            return None;
        }
        if self.is_zero() {
            return Some(0);
        }
        if self.limbs.len() > 2 {
            return None;
        }
        let mut mag: u64 = 0;
        for &limb in self.limbs.iter().rev() {
            mag = (mag << 32) | (limb as u64);
        }
        Some(mag)
    }

    pub fn pow2(k: u32) -> Self {
        let word_idx = (k / 32) as usize;
        let bit_idx = k % 32;
        let mut limbs = vec![0u32; word_idx + 1];
        limbs[word_idx] = 1u32 << bit_idx;
        Self { sign: 1, limbs }
    }

    /// Returns `Some(k)` if `self == 2^k - 1` for `k >= 0`.
    pub fn as_pow2_minus_one(&self) -> Option<u32> {
        if self.sign < 0 {
            return None;
        }
        if self.is_zero() {
            return Some(0);
        }
        let last = *self.limbs.last()?;
        for &w in &self.limbs[..self.limbs.len() - 1] {
            if w != u32::MAX {
                return None;
            }
        }
        let next = (last as u64) + 1;
        if next.is_power_of_two() {
            let bits = ((self.limbs.len() - 1) as u32) * 32 + next.trailing_zeros();
            Some(bits)
        } else {
            None
        }
    }

    /// Number of bits needed to represent a non-negative integer (0 for 0).
    pub fn bit_len(&self) -> u32 {
        if self.is_zero() {
            return 0;
        }
        let top = *self.limbs.last().unwrap();
        ((self.limbs.len() - 1) as u32) * 32 + (32 - top.leading_zeros())
    }

    fn normalize(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
        if self.limbs.is_empty() {
            self.sign = 0;
        }
    }

    fn cmp_mag(a: &[u32], b: &[u32]) -> Ordering {
        match a.len().cmp(&b.len()) {
            Ordering::Equal => {
                for (&x, &y) in a.iter().rev().zip(b.iter().rev()) {
                    match x.cmp(&y) {
                        Ordering::Equal => continue,
                        ord => return ord,
                    }
                }
                Ordering::Equal
            }
            ord => ord,
        }
    }

    fn add_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
        let len = a.len().max(b.len());
        let mut out = Vec::with_capacity(len + 1);
        let mut carry: u64 = 0;
        for i in 0..len {
            let av = *a.get(i).unwrap_or(&0) as u64;
            let bv = *b.get(i).unwrap_or(&0) as u64;
            let sum = av + bv + carry;
            out.push((sum & 0xFFFF_FFFF) as u32);
            carry = sum >> 32;
        }
        if carry > 0 {
            out.push(carry as u32);
        }
        out
    }

    /// Requires `a >= b`.
    fn sub_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
        let mut out = Vec::with_capacity(a.len());
        let mut borrow: i64 = 0;
        for (i, &limb) in a.iter().enumerate() {
            let av = limb as i64;
            let bv = *b.get(i).unwrap_or(&0) as i64;
            let mut diff = av - bv - borrow;
            if diff < 0 {
                diff += 1i64 << 32;
                borrow = 1;
            } else {
                borrow = 0;
            }
            out.push(diff as u32);
        }
        while out.last() == Some(&0) {
            out.pop();
        }
        out
    }

    fn mul_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
        if a.is_empty() || b.is_empty() {
            return Vec::new();
        }
        let mut out = vec![0u32; a.len() + b.len()];
        for (i, &av) in a.iter().enumerate() {
            let mut carry: u64 = 0;
            let av = av as u64;
            for (j, &bv) in b.iter().enumerate() {
                let prod = av * (bv as u64) + (out[i + j] as u64) + carry;
                out[i + j] = (prod & 0xFFFF_FFFF) as u32;
                carry = prod >> 32;
            }
            let mut k = i + b.len();
            while carry > 0 {
                let sum = (out[k] as u64) + carry;
                out[k] = (sum & 0xFFFF_FFFF) as u32;
                carry = sum >> 32;
                k += 1;
            }
        }
        while out.last() == Some(&0) {
            out.pop();
        }
        out
    }

    fn shl_bits_mag(a: &[u32], shift: u32) -> Vec<u32> {
        if a.is_empty() {
            return Vec::new();
        }
        let word_shift = (shift / 32) as usize;
        let bit_shift = shift % 32;
        let mut out = vec![0u32; word_shift + a.len() + usize::from(bit_shift > 0)];
        if bit_shift == 0 {
            out[word_shift..word_shift + a.len()].copy_from_slice(a);
        } else {
            let mut carry: u32 = 0;
            for (i, &w) in a.iter().enumerate() {
                out[word_shift + i] = (w << bit_shift) | carry;
                carry = w >> (32 - bit_shift);
            }
            if carry > 0 {
                out[word_shift + a.len()] = carry;
            }
        }
        while out.last() == Some(&0) {
            out.pop();
        }
        out
    }

    fn get_bit_mag(a: &[u32], bit: usize) -> bool {
        let w = bit / 32;
        let b = bit % 32;
        w < a.len() && ((a[w] >> b) & 1) != 0
    }

    fn set_bit_mag(a: &mut Vec<u32>, bit: usize) {
        let w = bit / 32;
        let b = bit % 32;
        if a.len() <= w {
            a.resize(w + 1, 0);
        }
        a[w] |= 1u32 << b;
    }

    /// Unsigned magnitude division returning `(q, r)` with `a = b * q + r, 0 <= r < b`.
    fn div_rem_mag(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
        debug_assert!(!b.is_empty(), "division by zero");
        match Self::cmp_mag(a, b) {
            Ordering::Less => return (Vec::new(), a.to_vec()),
            Ordering::Equal => return (vec![1], Vec::new()),
            Ordering::Greater => {}
        }
        // Fast path for single-limb divisor
        if b.len() == 1 {
            let d = b[0] as u64;
            let mut q = vec![0u32; a.len()];
            let mut rem: u64 = 0;
            for i in (0..a.len()).rev() {
                let cur = (rem << 32) | (a[i] as u64);
                q[i] = (cur / d) as u32;
                rem = cur % d;
            }
            while q.last() == Some(&0) {
                q.pop();
            }
            let r = if rem == 0 { Vec::new() } else { vec![rem as u32] };
            return (q, r);
        }

        // Binary long division (exact, clean, fast enough for verification)
        let n_bits = (a.len() - 1) * 32 + (32 - a.last().unwrap().leading_zeros() as usize);
        let mut q = Vec::new();
        let mut r: Vec<u32> = Vec::new();
        for bit in (0..n_bits).rev() {
            // r = (r << 1) | bit_i(a)
            if !r.is_empty() {
                r = Self::shl_bits_mag(&r, 1);
            }
            if Self::get_bit_mag(a, bit) {
                if r.is_empty() {
                    r.push(1);
                } else {
                    r[0] |= 1;
                }
            }
            if Self::cmp_mag(&r, b) != Ordering::Less {
                r = Self::sub_mag(&r, b);
                Self::set_bit_mag(&mut q, bit);
            }
        }
        while q.last() == Some(&0) {
            q.pop();
        }
        while r.last() == Some(&0) {
            r.pop();
        }
        (q, r)
    }

    /// Truncating division and remainder (toward zero, matching Demantoid `/` and `%`):
    /// `self == rhs * q + r`, `|r| < |rhs|`, sign(r) == sign(self) (or 0).
    pub fn tdiv_rem(&self, rhs: &Self) -> (Self, Self) {
        assert!(!rhs.is_zero(), "BigInt::tdiv_rem division by zero");
        if self.is_zero() {
            return (Self::zero(), Self::zero());
        }
        let (q_mag, r_mag) = Self::div_rem_mag(&self.limbs, &rhs.limbs);
        let mut q = Self {
            sign: if q_mag.is_empty() {
                0
            } else {
                self.sign * rhs.sign
            },
            limbs: q_mag,
        };
        let mut r = Self {
            sign: if r_mag.is_empty() { 0 } else { self.sign },
            limbs: r_mag,
        };
        q.normalize();
        r.normalize();
        (q, r)
    }

    pub fn tdiv(&self, rhs: &Self) -> Self {
        self.tdiv_rem(rhs).0
    }

    pub fn tmod(&self, rhs: &Self) -> Self {
        self.tdiv_rem(rhs).1
    }

    /// Floor division `floor(self / rhs)` for `rhs != 0`.
    pub fn div_floor(&self, rhs: &Self) -> Self {
        let (q, r) = self.tdiv_rem(rhs);
        if !r.is_zero() && (self.sign != rhs.sign) {
            &q - &BigInt::one()
        } else {
            q
        }
    }

    /// Ceiling division `ceil(self / rhs)` for `rhs != 0`.
    pub fn div_ceil(&self, rhs: &Self) -> Self {
        let (q, r) = self.tdiv_rem(rhs);
        if !r.is_zero() && (self.sign == rhs.sign) {
            &q + &BigInt::one()
        } else {
            q
        }
    }

    /// Greatest common divisor (always >= 0).
    pub fn gcd(&self, other: &Self) -> Self {
        let mut a = self.abs();
        let mut b = other.abs();
        while !b.is_zero() {
            let r = a.tmod(&b);
            a = b;
            b = r;
        }
        a
    }

    pub fn lcm(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let g = self.gcd(other);
        &(self.abs().tdiv(&g)) * &other.abs()
    }

    /// Bitwise AND for non-negative integers (returns None if either is negative).
    pub fn bit_and_nonneg(&self, other: &Self) -> Option<Self> {
        if self.is_neg() || other.is_neg() {
            return None;
        }
        let len = self.limbs.len().min(other.limbs.len());
        let mut limbs = Vec::with_capacity(len);
        for i in 0..len {
            limbs.push(self.limbs[i] & other.limbs[i]);
        }
        let mut out = Self { sign: 1, limbs };
        out.normalize();
        Some(out)
    }

    pub fn bit_or_nonneg(&self, other: &Self) -> Option<Self> {
        if self.is_neg() || other.is_neg() {
            return None;
        }
        let len = self.limbs.len().max(other.limbs.len());
        let mut limbs = Vec::with_capacity(len);
        for i in 0..len {
            let a = *self.limbs.get(i).unwrap_or(&0);
            let b = *other.limbs.get(i).unwrap_or(&0);
            limbs.push(a | b);
        }
        let mut out = Self { sign: 1, limbs };
        out.normalize();
        Some(out)
    }

    pub fn bit_xor_nonneg(&self, other: &Self) -> Option<Self> {
        if self.is_neg() || other.is_neg() {
            return None;
        }
        let len = self.limbs.len().max(other.limbs.len());
        let mut limbs = Vec::with_capacity(len);
        for i in 0..len {
            let a = *self.limbs.get(i).unwrap_or(&0);
            let b = *other.limbs.get(i).unwrap_or(&0);
            limbs.push(a ^ b);
        }
        let mut out = Self { sign: 1, limbs };
        out.normalize();
        Some(out)
    }
}

impl Ord for BigInt {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.sign.cmp(&other.sign) {
            Ordering::Equal => match self.sign {
                0 => Ordering::Equal,
                1 => Self::cmp_mag(&self.limbs, &other.limbs),
                _ => Self::cmp_mag(&other.limbs, &self.limbs),
            },
            ord => ord,
        }
    }
}

impl PartialOrd for BigInt {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Neg for &BigInt {
    type Output = BigInt;
    fn neg(self) -> BigInt {
        BigInt {
            sign: -self.sign,
            limbs: self.limbs.clone(),
        }
    }
}

impl Neg for BigInt {
    type Output = BigInt;
    fn neg(mut self) -> BigInt {
        self.sign = -self.sign;
        self
    }
}

impl Add for &BigInt {
    type Output = BigInt;
    fn add(self, rhs: &BigInt) -> BigInt {
        if self.is_zero() {
            return rhs.clone();
        }
        if rhs.is_zero() {
            return self.clone();
        }
        if self.sign == rhs.sign {
            BigInt {
                sign: self.sign,
                limbs: BigInt::add_mag(&self.limbs, &rhs.limbs),
            }
        } else {
            match BigInt::cmp_mag(&self.limbs, &rhs.limbs) {
                Ordering::Equal => BigInt::zero(),
                Ordering::Greater => {
                    let mut res = BigInt {
                        sign: self.sign,
                        limbs: BigInt::sub_mag(&self.limbs, &rhs.limbs),
                    };
                    res.normalize();
                    res
                }
                Ordering::Less => {
                    let mut res = BigInt {
                        sign: rhs.sign,
                        limbs: BigInt::sub_mag(&rhs.limbs, &self.limbs),
                    };
                    res.normalize();
                    res
                }
            }
        }
    }
}

impl Add for BigInt {
    type Output = BigInt;
    fn add(self, rhs: BigInt) -> BigInt {
        &self + &rhs
    }
}

impl Sub for &BigInt {
    type Output = BigInt;
    fn sub(self, rhs: &BigInt) -> BigInt {
        if rhs.is_zero() {
            return self.clone();
        }
        let neg_rhs = BigInt {
            sign: -rhs.sign,
            limbs: rhs.limbs.clone(),
        };
        self + &neg_rhs
    }
}

impl Sub for BigInt {
    type Output = BigInt;
    fn sub(self, rhs: BigInt) -> BigInt {
        &self - &rhs
    }
}

impl Mul for &BigInt {
    type Output = BigInt;
    fn mul(self, rhs: &BigInt) -> BigInt {
        if self.is_zero() || rhs.is_zero() {
            return BigInt::zero();
        }
        let mut res = BigInt {
            sign: self.sign * rhs.sign,
            limbs: BigInt::mul_mag(&self.limbs, &rhs.limbs),
        };
        res.normalize();
        res
    }
}

impl Mul for BigInt {
    type Output = BigInt;
    fn mul(self, rhs: BigInt) -> BigInt {
        &self * &rhs
    }
}

impl fmt::Display for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_zero() {
            return write!(f, "0");
        }
        if self.sign < 0 {
            write!(f, "-")?;
        }
        let mut cur = self.abs();
        let base = BigInt::from_u64(1_000_000_000);
        let mut chunks = Vec::new();
        while !cur.is_zero() {
            let (q, r) = cur.tdiv_rem(&base);
            chunks.push(r.to_u64().unwrap_or(0));
            cur = q;
        }
        if let Some(top) = chunks.pop() {
            write!(f, "{top}")?;
            for c in chunks.into_iter().rev() {
                write!(f, "{c:09}")?;
            }
        }
        Ok(())
    }
}

impl fmt::Debug for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

/// Exact reduced rational number `num / den` with `den > 0` and `gcd(|num|, den) == 1`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct BigRat {
    pub num: BigInt,
    pub den: BigInt,
}

impl BigRat {
    #[inline]
    pub fn zero() -> Self {
        Self {
            num: BigInt::zero(),
            den: BigInt::one(),
        }
    }

    #[inline]
    pub fn one() -> Self {
        Self {
            num: BigInt::one(),
            den: BigInt::one(),
        }
    }

    #[inline]
    pub fn from_int(n: BigInt) -> Self {
        Self {
            num: n,
            den: BigInt::one(),
        }
    }

    #[inline]
    pub fn from_i64(n: i64) -> Self {
        Self::from_int(BigInt::from_i64(n))
    }

    pub fn new(mut num: BigInt, mut den: BigInt) -> Self {
        assert!(!den.is_zero(), "BigRat denominator cannot be zero");
        if num.is_zero() {
            return Self::zero();
        }
        if den.is_neg() {
            num = -num;
            den = -den;
        }
        let g = num.gcd(&den);
        if !g.is_one() {
            num = num.tdiv(&g);
            den = den.tdiv(&g);
        }
        Self { num, den }
    }

    #[inline]
    pub fn is_zero(&self) -> bool {
        self.num.is_zero()
    }

    #[inline]
    pub fn is_pos(&self) -> bool {
        self.num.is_pos()
    }

    #[inline]
    pub fn is_neg(&self) -> bool {
        self.num.is_neg()
    }

    #[inline]
    pub fn is_int(&self) -> bool {
        self.den.is_one()
    }

    pub fn floor(&self) -> BigInt {
        self.num.div_floor(&self.den)
    }

    pub fn ceil(&self) -> BigInt {
        self.num.div_ceil(&self.den)
    }

    /// Fractional part `self - floor(self) in [0, 1)`.
    pub fn frac(&self) -> BigRat {
        let fl = self.floor();
        self - &BigRat::from_int(fl)
    }

    pub fn recip(&self) -> Self {
        assert!(!self.is_zero(), "BigRat::recip of zero");
        Self::new(self.den.clone(), self.num.clone())
    }

    pub fn div(&self, rhs: &Self) -> Self {
        assert!(!rhs.is_zero(), "BigRat division by zero");
        Self::new(&self.num * &rhs.den, &self.den * &rhs.num)
    }
}

impl Ord for BigRat {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.den == other.den {
            self.num.cmp(&other.num)
        } else {
            (&self.num * &other.den).cmp(&(&other.num * &self.den))
        }
    }
}

impl PartialOrd for BigRat {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Neg for &BigRat {
    type Output = BigRat;
    fn neg(self) -> BigRat {
        BigRat {
            num: -&self.num,
            den: self.den.clone(),
        }
    }
}

impl Neg for BigRat {
    type Output = BigRat;
    fn neg(mut self) -> BigRat {
        self.num = -self.num;
        self
    }
}

impl Add for &BigRat {
    type Output = BigRat;
    fn add(self, rhs: &BigRat) -> BigRat {
        if self.is_zero() {
            return rhs.clone();
        }
        if rhs.is_zero() {
            return self.clone();
        }
        if self.den == rhs.den {
            BigRat::new(&self.num + &rhs.num, self.den.clone())
        } else {
            BigRat::new(
                &(&self.num * &rhs.den) + &(&rhs.num * &self.den),
                &self.den * &rhs.den,
            )
        }
    }
}

impl Sub for &BigRat {
    type Output = BigRat;
    fn sub(self, rhs: &BigRat) -> BigRat {
        if rhs.is_zero() {
            return self.clone();
        }
        if self.den == rhs.den {
            BigRat::new(&self.num - &rhs.num, self.den.clone())
        } else {
            BigRat::new(
                &(&self.num * &rhs.den) - &(&rhs.num * &self.den),
                &self.den * &rhs.den,
            )
        }
    }
}

impl Mul for &BigRat {
    type Output = BigRat;
    fn mul(self, rhs: &BigRat) -> BigRat {
        if self.is_zero() || rhs.is_zero() {
            return BigRat::zero();
        }
        BigRat::new(&self.num * &rhs.num, &self.den * &rhs.den)
    }
}

impl fmt::Display for BigRat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den.is_one() {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}

impl fmt::Debug for BigRat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bigint_large_arithmetic_and_tdiv_tmod() {
        let i64_min = BigInt::from_i128(i64::MIN as i128);
        let u64_max = BigInt::from_u128(u64::MAX as u128);
        assert_eq!(i64_min.to_string(), "-9223372036854775808");
        assert_eq!(u64_max.to_string(), "18446744073709551615");

        let prod = &u64_max * &u64_max;
        let (q, r) = prod.tdiv_rem(&u64_max);
        assert_eq!(q, u64_max);
        assert!(r.is_zero());

        // Truncating division toward zero
        assert_eq!(BigInt::from_i64(-7).tdiv(&BigInt::from_i64(2)), BigInt::from_i64(-3));
        assert_eq!(BigInt::from_i64(-7).tmod(&BigInt::from_i64(2)), BigInt::from_i64(-1));
        assert_eq!(BigInt::from_i64(-7).div_floor(&BigInt::from_i64(2)), BigInt::from_i64(-4));
        assert_eq!(BigInt::from_i64(-7).div_ceil(&BigInt::from_i64(2)), BigInt::from_i64(-3));
        assert_eq!(BigInt::from_i64(7).div_floor(&BigInt::from_i64(2)), BigInt::from_i64(3));
        assert_eq!(BigInt::from_i64(7).div_ceil(&BigInt::from_i64(2)), BigInt::from_i64(4));

        assert_eq!(BigInt::from_i64(255).as_pow2_minus_one(), Some(8));
        assert_eq!(BigInt::from_i64(4095).as_pow2_minus_one(), Some(12));
        assert_eq!(BigInt::from_i64(254).as_pow2_minus_one(), None);
    }

    #[test]
    fn bigrat_ops_and_frac() {
        let a = BigRat::new(BigInt::from_i64(-1), BigInt::from_i64(256));
        assert_eq!(a.floor(), BigInt::from_i64(-1));
        assert_eq!(a.ceil(), BigInt::from_i64(0));
        assert_eq!(
            a.frac(),
            BigRat::new(BigInt::from_i64(255), BigInt::from_i64(256))
        );
    }

    #[test]
    fn parse_radix_invalid_and_edge_cases() {
        assert_eq!(BigInt::parse_radix("10", 0), None);
        assert_eq!(BigInt::parse_radix("10", 1), None);
        assert_eq!(BigInt::parse_radix("10", 37), None);
        assert_eq!(BigInt::parse_radix("-ff", 16), Some(BigInt::from_i64(-255)));
        assert_eq!(BigInt::parse_radix("-0", 10), Some(BigInt::zero()));
        assert_eq!(BigInt::from_i128(i128::MIN).to_i128(), Some(i128::MIN));
        assert_eq!(BigInt::from_i128(i128::MAX).to_i128(), Some(i128::MAX));
    }
}
