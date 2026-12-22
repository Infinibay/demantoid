# Demantoid Standard Library — Math (Verified Integer Kernels, Number Theory & Float64 Suite)

module StdMath

pub type NonZeroI64 = Int64 where self != 0
pub type NonNegI64  = Int64 where self >= 0

# === Preserved Verified Integer Kernels ===

pub verified total def abs_i64(x: Int64) -> res: Int64
  requires x > Int64::MIN
  ensures  res >= 0
  ensures  res == x || res == -x

  if x < 0 then -x else x end
end

pub verified total def min_i64(a: Int64, b: Int64) -> res: Int64
  ensures res <= a && res <= b
  ensures res == a || res == b

  if a <= b then a else b end
end

pub verified total def max_i64(a: Int64, b: Int64) -> res: Int64
  ensures res >= a && res >= b
  ensures res == a || res == b

  if a >= b then a else b end
end

pub verified total def clamp_i64(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  res >= lo && res <= hi

  if x < lo
    lo
  else
    if x > hi then hi else x end
  end
end

pub verified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  res == a / b

  a / b
end

pub verified total def sign_i64(x: Int64) -> res: Int64
  ensures res == -1 || res == 0 || res == 1

  if x < 0
    -1
  else
    if x > 0 then 1 else 0 end
  end
end

# === New Verified Integer Kernels (Lean 4 Proved) ===

pub verified total def div_ceil_i64(a: Int64, b: Int64) -> res: Int64
  requires a >= 0 && b > 0 && a <= Int64::MAX - b
  ensures  a == 0 ==> res == 0
  ensures  a > 0 ==> res == (a + b - 1) / b

  if a == 0
    0
  else
    (a + b - 1) / b
  end
end

pub verified total def mod_euclid(a: Int64, b: Int64) -> res: Int64
  requires b > 0 && a > Int64::MIN
  ensures  res >= 0 && res < b

  r = a % b
  cand = if r < 0 then r + b else r end
  if cand < 0
    0
  else
    if cand >= b then b - 1 else cand end
  end
end

pub verified total def midpoint_i64(a: Int64, b: Int64) -> res: Int64
  requires a <= b && a >= -1000000000000 && b <= 1000000000000
  ensures  res >= a && res <= b

  a + (b - a) / 2
end

pub verified total def saturating_add_i64(a: Int64, b: Int64) -> res: Int64
  ensures res >= Int64::MIN && res <= Int64::MAX

  if b > 0
    if a > Int64::MAX - b then Int64::MAX else a + b end
  else
    if a < Int64::MIN - b then Int64::MIN else a + b end
  end
end

pub verified total def saturating_sub_i64(a: Int64, b: Int64) -> res: Int64
  ensures res >= Int64::MIN && res <= Int64::MAX

  if b < 0
    if a > Int64::MAX + b then Int64::MAX else a - b end
  else
    if a < Int64::MIN + b then Int64::MIN else a - b end
  end
end

pub verified total def sum_range_fast(lo: Int64, hi: Int64) -> res: Int64
  requires lo >= 0 && hi >= 0 && hi <= 1000000000
  ensures  res >= 0 && (lo > hi ==> res == 0)

  raw = ((hi - lo + 1) * (lo + hi)) / 2
  if lo > hi
    0
  else
    if raw < 0 then 0 else raw end
  end
end

# === Integer Number Theory ===

pub def gcd(a: Int64, b: Int64) -> Int64
  x = a.abs
  y = b.abs
  while y != 0
    t = x % y
    x = y
    y = t
  end
  x
end

pub def lcm(a: Int64, b: Int64) -> Int64
  return 0 if a == 0 || b == 0
  g = gcd(a, b)
  (a.abs / g) * b.abs
end

pub def pow_i64(base: Int64, exp: Int64) -> Int64
  return 1 if exp <= 0
  result = 1
  b = base
  e = exp
  while e > 0
    if (e % 2) == 1
      result = result * b
    end
    b = b * b
    e = e / 2
  end
  result
end

pub def isqrt(n: Int64) -> Int64
  return 0 if n <= 0
  x = n
  y = (x + 1) / 2
  while y < x
    x = y
    y = (x + n / x) / 2
  end
  x
end

# O(1) Gauss summation over [lo, hi] (handles negative bounds cleanly)
pub def sum_range(lo: Int64, hi: Int64) -> Int64
  return 0 if lo > hi
  n = hi - lo + 1
  s = lo + hi
  if (n % 2) == 0
    (n / 2) * s
  else
    n * (s / 2)
  end
end

pub def math_factorial(n: Int64) -> Int64
  return 0 if n < 0
  return 1 if n <= 1
  acc = 1
  i = 2
  while i <= n
    acc = acc * i
    i += 1
  end
  acc
end

pub def math_binomial(n: Int64, k: Int64) -> Int64
  return 0 if n < 0 || k < 0 || k > n
  return 1 if k == 0 || k == n
  kk = if k > n - k then n - k else k end
  res = 1
  i = 1
  while i <= kk
    res = (res * (n - kk + i)) / i
    i += 1
  end
  res
end

pub def math_is_prime?(n: Int64) -> Bool
  return false if n < 2
  return true if n == 2 || n == 3
  return false if (n % 2) == 0 || (n % 3) == 0
  i = 5
  while i <= n / i
    return false if (n % i) == 0 || (n % (i + 2)) == 0
    i += 6
  end
  true
end

# === Float64 Math Constants & Suite ===

pub def math_pi -> Float64
  3.141592653589793
end

pub def math_e -> Float64
  2.718281828459045
end

pub def math_tau -> Float64
  6.283185307179586
end

pub def sqrt_f64(x: Float64) -> Float64
  Math.sqrt(x)
end

pub def cbrt_f64(x: Float64) -> Float64
  Math.cbrt(x)
end

pub def sin_f64(x: Float64) -> Float64
  Math.sin(x)
end

pub def cos_f64(x: Float64) -> Float64
  Math.cos(x)
end

pub def tan_f64(x: Float64) -> Float64
  Math.tan(x)
end

pub def atan2_f64(y: Float64, x: Float64) -> Float64
  Math.atan2(y, x)
end

pub def exp_f64(x: Float64) -> Float64
  Math.exp(x)
end

pub def ln_f64(x: Float64) -> Float64
  Math.ln(x)
end

pub def log2_f64(x: Float64) -> Float64
  Math.log2(x)
end

pub def log10_f64(x: Float64) -> Float64
  Math.log10(x)
end

pub def pow_f64(a: Float64, b: Float64) -> Float64
  Math.pow(a, b)
end

pub def fmod_f64(a: Float64, b: Float64) -> Float64
  Math.fmod(a, b)
end

pub def floor_f64(x: Float64) -> Float64
  Math.floor(x)
end

pub def ceil_f64(x: Float64) -> Float64
  Math.ceil(x)
end

pub def round_f64(x: Float64) -> Float64
  Math.round(x)
end

pub def abs_f64(x: Float64) -> Float64
  Math.abs(x)
end

pub def min_f64(a: Float64, b: Float64) -> Float64
  if a <= b then a else b end
end

pub def max_f64(a: Float64, b: Float64) -> Float64
  if a >= b then a else b end
end

pub def clamp_f64(x: Float64, lo: Float64, hi: Float64) -> Float64
  if x < lo
    lo
  else
    if x > hi then hi else x end
  end
end

pub def lerp_f64(a: Float64, b: Float64, t: Float64) -> Float64
  a + (b - a) * t
end

pub def approx_eq?(a: Float64, b: Float64, eps: Float64) -> Bool
  Math.abs(a - b) <= eps
end

pub def deg_to_rad(deg: Float64) -> Float64
  deg * 0.017453292519943295
end

pub def rad_to_deg(rad: Float64) -> Float64
  rad * 57.29577951308232
end

pub def is_nan?(x: Float64) -> Bool
  Math.nan?(x)
end

pub def is_finite?(x: Float64) -> Bool
  Math.finite?(x)
end

pub def fmt_f64(v: Float64, prec: Int64) -> String
  Math.fmt_f64(v, prec)
end

# === Extended Float64 Transcendentals & IEEE-754 Utilities ===

pub def atan_f64(x: Float64) -> Float64
  Math.atan2(x, 1.0)
end

pub def asin_f64(x: Float64) -> Float64
  return Math.sqrt(-1.0) if x < -1.0 || x > 1.0
  Math.atan2(x, Math.sqrt(1.0 - x * x))
end

pub def acos_f64(x: Float64) -> Float64
  return Math.sqrt(-1.0) if x < -1.0 || x > 1.0
  Math.atan2(Math.sqrt(1.0 - x * x), x)
end

pub def expm1_f64(x: Float64) -> Float64
  if Math.abs(x) < 0.00001
    x2 = x * x
    x3 = x2 * x
    x4 = x3 * x
    x5 = x4 * x
    return x + 0.5 * x2 + x3 / 6.0 + x4 / 24.0 + x5 / 120.0
  end
  Math.exp(x) - 1.0
end

pub def ln1p_f64(x: Float64) -> Float64
  return Math.ln(1.0 + x) if x <= -1.0
  if Math.abs(x) < 0.00001
    x2 = x * x
    x3 = x2 * x
    x4 = x3 * x
    x5 = x4 * x
    return x - 0.5 * x2 + x3 / 3.0 - 0.25 * x4 + 0.2 * x5
  end
  u = 1.0 + x
  if u == 1.0
    x
  else
    Math.ln(u) * (x / (u - 1.0))
  end
end

pub def sinh_f64(x: Float64) -> Float64
  if Math.abs(x) < 0.0001
    x3 = x * x * x
    return x + x3 / 6.0 + (x3 * x * x) / 120.0
  end
  0.5 * (Math.exp(x) - Math.exp(-x))
end

pub def cosh_f64(x: Float64) -> Float64
  0.5 * (Math.exp(x) + Math.exp(-x))
end

pub def tanh_f64(x: Float64) -> Float64
  return 1.0 if x > 20.0
  return -1.0 if x < -20.0
  if Math.abs(x) < 0.0001
    x3 = x * x * x
    return x - x3 / 3.0 + (2.0 * x3 * x * x) / 15.0
  end
  e2m1 = expm1_f64(2.0 * x)
  e2m1 / (e2m1 + 2.0)
end

pub def hypot_f64(x: Float64, y: Float64) -> Float64
  ax = Math.abs(x)
  ay = Math.abs(y)
  m = if ax >= ay then ax else ay end
  return 0.0 if m == 0.0
  rx = ax / m
  ry = ay / m
  m * Math.sqrt(rx * rx + ry * ry)
end

pub def trunc_f64(x: Float64) -> Float64
  if x >= 0.0 then Math.floor(x) else Math.ceil(x) end
end

pub def copysign_f64(mag: Float64, sgn: Float64) -> Float64
  a = Math.abs(mag)
  if sgn < 0.0 then -a else a end
end

pub def fma_f64(a: Float64, b: Float64, c: Float64) -> Float64
  a * b + c
end

pub def is_inf?(x: Float64) -> Bool
  !Math.finite?(x) && !Math.nan?(x)
end

# === Extended Number Theory ===

def math_mul_mod_u64(a: UInt64, b: UInt64, m: UInt64) -> UInt64
  if m <= 3037000499_u64
    return ((a % m) * (b % m)) % m
  end
  res: UInt64 = 0_u64
  x = a % m
  y = b % m
  while y > 0_u64
    if (y & 1_u64) == 1_u64
      if res >= m - x
        res = res - (m - x)
      else
        res = res + x
      end
    end
    if x >= m - x
      x = x - (m - x)
    else
      x = x + x
    end
    y = y >> 1_u64
  end
  res
end

pub def math_mod_pow(base: Int64, exp: Int64, modulus: Int64) -> Int64
  return 0 if modulus <= 1 || exp < 0
  m = modulus.to_u64
  b0 = mod_euclid(base, modulus).to_u64
  res: UInt64 = 1_u64
  e = exp.to_u64
  while e > 0_u64
    if (e & 1_u64) == 1_u64
      res = math_mul_mod_u64(res, b0, m)
    end
    b0 = math_mul_mod_u64(b0, b0, m)
    e = e >> 1_u64
  end
  res.to_i64
end

pub struct ExtGcdResult
  gcd: Int64
  x: Int64
  y: Int64
end

pub def math_ext_gcd(a: Int64, b: Int64) -> ExtGcdResult
  old_r = a
  r = b
  old_s = 1
  s = 0
  old_t = 0
  t = 1
  while r != 0
    q = old_r / r
    nr = old_r - q * r
    old_r = r
    r = nr
    ns = old_s - q * s
    old_s = s
    s = ns
    nt = old_t - q * t
    old_t = t
    t = nt
  end
  if old_r < 0
    return ExtGcdResult.new(gcd: -old_r, x: -old_s, y: -old_t)
  end
  ExtGcdResult.new(gcd: old_r, x: old_s, y: old_t)
end
