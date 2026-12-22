# Demantoid Standard Library — Complex Numbers (Zero-Heap)
# 100% `no_alloc`: IEEE-754 Float64 Complex arithmetic, polar form, complex exponential,
# and Lean-4 verified butterfly/FFT index kernels. (Heap `cplx_fft`/`cplx_ifft` over
# `Array[Complex]` live in `std/linalg.dm` so `std/complex.dm` stays strictly `no_alloc`.)

module StdComplex
no_alloc

# === Verified Complex / FFT Index Kernels (Lean 4 Proved) ===

pub verified total def cplx_butterfly_valid?(i: UInt64, half: UInt64, n: UInt64) -> res: Bool
  requires half > 0 && n > 0 && i < n
  ensures  res == (i + half < n)

  i + half < n
end

pub verified total def cplx_stride_stages(n: UInt64) -> res: UInt64
  requires n >= 1 && n <= 65536
  ensures  res <= n

  n / 2
end

pub verified total def cplx_quadrant_sign(q: Int64) -> res: Int64
  ensures res == 1 || res == -1

  if (q % 2) == 0
    1
  else
    -1
  end
end

# === Complex64 Struct ===

pub struct Complex
  re: Float64
  im: Float64
end

impl Complex
  pub def zero -> Complex
    Complex.new(re: 0.0, im: 0.0)
  end

  pub def one -> Complex
    Complex.new(re: 1.0, im: 0.0)
  end

  pub def imag_unit -> Complex
    Complex.new(re: 0.0, im: 1.0)
  end

  pub def from_polar(r: Float64, theta: Float64) -> Complex
    Complex.new(re: r * Math.cos(theta), im: r * Math.sin(theta))
  end

  pub def add(other: Complex) -> Complex
    Complex.new(re: @re + other.re, im: @im + other.im)
  end

  pub def sub(other: Complex) -> Complex
    Complex.new(re: @re - other.re, im: @im - other.im)
  end

  pub def mul(other: Complex) -> Complex
    Complex.new(
      re: @re * other.re - @im * other.im,
      im: @re * other.im + @im * other.re
    )
  end

  pub def div(other: Complex) -> Complex
    denom = other.re * other.re + other.im * other.im
    if denom == 0.0
      return Complex.new(re: 0.0, im: 0.0)
    end
    Complex.new(
      re: (@re * other.re + @im * other.im) / denom,
      im: (@im * other.re - @re * other.im) / denom
    )
  end

  pub def conj -> Complex
    Complex.new(re: @re, im: -@im)
  end

  pub def neg -> Complex
    Complex.new(re: -@re, im: -@im)
  end

  pub def scale(s: Float64) -> Complex
    Complex.new(re: @re * s, im: @im * s)
  end

  pub def norm_sq -> Float64
    @re * @re + @im * @im
  end

  pub def norm -> Float64
    Math.sqrt(@re * @re + @im * @im)
  end

  pub def arg -> Float64
    Math.atan2(@im, @re)
  end

  pub def exp -> Complex
    er = Math.exp(@re)
    Complex.new(re: er * Math.cos(@im), im: er * Math.sin(@im))
  end

  pub def approx_eq?(other: Complex, eps: Float64) -> Bool
    Math.abs(@re - other.re) <= eps && Math.abs(@im - other.im) <= eps
  end
end

# === Module-Prefixed Functional API ===

pub def cplx_new(re: Float64, im: Float64) -> Complex
  Complex.new(re: re, im: im)
end

pub def cplx_from_polar(r: Float64, theta: Float64) -> Complex
  Complex.from_polar(r, theta)
end

pub def cplx_add(a: Complex, b: Complex) -> Complex
  a.add(b)
end

pub def cplx_sub(a: Complex, b: Complex) -> Complex
  a.sub(b)
end

pub def cplx_mul(a: Complex, b: Complex) -> Complex
  a.mul(b)
end

pub def cplx_div(a: Complex, b: Complex) -> Complex
  a.div(b)
end

pub def cplx_conj(a: Complex) -> Complex
  a.conj
end

pub def cplx_norm_sq(a: Complex) -> Float64
  a.norm_sq
end

pub def cplx_norm(a: Complex) -> Float64
  a.norm
end

pub def cplx_arg(a: Complex) -> Float64
  a.arg
end

pub def cplx_exp(a: Complex) -> Complex
  a.exp
end

pub def cplx_approx_eq?(a: Complex, b: Complex, eps: Float64) -> Bool
  a.approx_eq?(b, eps)
end
