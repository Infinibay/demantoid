# Demantoid Standard Library — Linear Algebra & ML Primitives
# Verified matrix indexing/SIMD tiling, LLVM `Vec4f64` SIMD-accelerated `dot` & `matmul`,
# dense `Matrix` operations, decompositions (LU, QR, Cholesky), and Radix-2 FFT/IFFT.

module StdMathLinalg

import std.prelude
import std.error
import std.math
import std.core.simd

# ============================================================
# Verified Matrix Index & SIMD Loop Bound Kernels (Formally Verified)
# ============================================================

pub verified total def mat_index(r: Int64, c: Int64, rows: Int64, cols: Int64) -> res: Int64
  requires rows > 0 && cols > 0 && rows <= 1000000000 && cols <= 1000000000 && r >= 0 && r < rows && c >= 0 && c < cols
  ensures  res == r * cols + c
  ensures  r == 0 ==> (res >= 0 && res < cols)

  r * cols + c
end

pub verified total def mat_transpose_index(r: Int64, c: Int64, rows: Int64, cols: Int64) -> res: Int64
  requires rows > 0 && cols > 0 && rows <= 1000000000 && cols <= 1000000000 && r >= 0 && r < rows && c >= 0 && c < cols
  ensures  res == c * rows + r
  ensures  c == 0 ==> (res >= 0 && res < rows)

  c * rows + r
end

pub verified total def simd4_limit(n: Int64) -> res: Int64
  requires n >= 0
  ensures  res >= 0 && res <= n && (res % 4) == 0 && n - res < 4

  n - (n % 4)
end

pub verified total def tile4_end(start: Int64, n: Int64) -> res: Int64
  requires start >= 0 && start < n && n <= 1000000000
  ensures  res > start && res <= n && res - start <= 4

  if start + 4 < n
    start + 4
  else
    n
  end
end

# ============================================================
# Vector Operations (Array[Float64], SIMD-Accelerated via Vec4f64)
# ============================================================

pub def zeros_vec(n: Int64) -> Array[Float64]
  return Array[Float64].new if n <= 0
  out = Array[Float64].with_capacity(n.to_u64)
  i = 0
  while i < n
    out.push!(0.0)
    i += 1
  end
  out
end

# 4-wide native LLVM SIMD (`f64x4` FMA + direct vector loads + multiversion AVX2/FMA/NEON) dot product
#[multiversion("x86_64:avx2,fma", "aarch64:neon")]
pub def dot(a: Array[Float64], b: Array[Float64]) -> Float64
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  lim = simd4_limit(n)
  pa = a.as_ptr
  pb = b.as_ptr
  vacc = f64x4.splat(0.0)
  i = 0
  while i < lim
    off = i * 8
    va = f64x4.load(pa, off)
    vb = f64x4.load(pb, off)
    vacc = va.fma(vb, vacc)
    i += 4
  end
  acc = vacc.sum
  while i < n
    acc += a[i] * b[i]
    i += 1
  end
  acc
end

#[multiversion("x86_64:avx2,fma", "aarch64:neon")]
pub def l1_norm(a: Array[Float64]) -> Float64
  n = a.size.to_int
  lim = simd4_limit(n)
  pa = a.as_ptr
  vz = f64x4.splat(0.0)
  vacc = vz
  i = 0
  while i < lim
    va = f64x4.load(pa, i * 8)
    vacc = vacc + va.max(vz - va)
    i += 4
  end
  acc = vacc.sum
  while i < n
    acc += Math.abs(a[i])
    i += 1
  end
  acc
end

pub def l2_norm(a: Array[Float64]) -> Float64
  Math.sqrt(dot(a, a))
end

pub def normalize(a: Array[Float64]) -> Array[Float64]
  n = a.size.to_int
  norm = l2_norm(a)
  return zeros_vec(n) if norm == 0.0
  vec_scale(a, 1.0 / norm)
end

#[multiversion("x86_64:avx2,fma", "aarch64:neon")]
pub def vec_add(a: Array[Float64], b: Array[Float64]) -> Array[Float64]
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  out = zeros_vec(n)
  lim = simd4_limit(n)
  pa = a.as_ptr
  pb = b.as_ptr
  po = out.as_mut_ptr
  i = 0
  while i < lim
    off = i * 8
    (f64x4.load(pa, off) + f64x4.load(pb, off)).store(po, off)
    i += 4
  end
  while i < n
    out[i] = a[i] + b[i]
    i += 1
  end
  out
end

#[multiversion("x86_64:avx2,fma", "aarch64:neon")]
pub def vec_sub(a: Array[Float64], b: Array[Float64]) -> Array[Float64]
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  out = zeros_vec(n)
  lim = simd4_limit(n)
  pa = a.as_ptr
  pb = b.as_ptr
  po = out.as_mut_ptr
  i = 0
  while i < lim
    off = i * 8
    (f64x4.load(pa, off) - f64x4.load(pb, off)).store(po, off)
    i += 4
  end
  while i < n
    out[i] = a[i] - b[i]
    i += 1
  end
  out
end

#[multiversion("x86_64:avx2,fma", "aarch64:neon")]
pub def vec_scale(a: Array[Float64], s: Float64) -> Array[Float64]
  n = a.size.to_int
  out = zeros_vec(n)
  lim = simd4_limit(n)
  pa = a.as_ptr
  po = out.as_mut_ptr
  vs = f64x4.splat(s)
  i = 0
  while i < lim
    off = i * 8
    (f64x4.load(pa, off) * vs).store(po, off)
    i += 4
  end
  while i < n
    out[i] = a[i] * s
    i += 1
  end
  out
end

#[multiversion("x86_64:avx2,fma", "aarch64:neon")]
pub def cosine_sim(a: Array[Float64], b: Array[Float64]) -> Float64
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  return 0.0 if n == 0

  lim = simd4_limit(n)
  pa = a.as_ptr
  pb = b.as_ptr
  vdot = f64x4.splat(0.0)
  vna = f64x4.splat(0.0)
  vnb = f64x4.splat(0.0)
  i = 0
  while i < lim
    off = i * 8
    va = f64x4.load(pa, off)
    vb = f64x4.load(pb, off)
    vdot = va.fma(vb, vdot)
    vna = va.fma(va, vna)
    vnb = vb.fma(vb, vnb)
    i += 4
  end
  dsum = vdot.sum
  na2 = vna.sum
  nb2 = vnb.sum
  while i < n
    sa = a[i]
    sb = b[i]
    dsum += sa * sb
    na2 += sa * sa
    nb2 += sb * sb
    i += 1
  end
  denom = Math.sqrt(na2) * Math.sqrt(nb2)
  return 0.0 if denom == 0.0
  dsum / denom
end

#[multiversion("x86_64:avx2,fma", "aarch64:neon")]
pub def euclidean_dist(a: Array[Float64], b: Array[Float64]) -> Float64
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  lim = simd4_limit(n)
  pa = a.as_ptr
  pb = b.as_ptr
  vacc = f64x4.splat(0.0)
  i = 0
  while i < lim
    off = i * 8
    d = f64x4.load(pa, off) - f64x4.load(pb, off)
    vacc = d.fma(d, vacc)
    i += 4
  end
  acc = vacc.sum
  while i < n
    d = a[i] - b[i]
    acc += d * d
    i += 1
  end
  Math.sqrt(acc)
end

pub def argmax(a: Array[Float64]) -> Int64
  n = a.size.to_int
  return -1 if n == 0
  best_i = 0
  best_v = a[0]
  i = 1
  while i < n
    v = a[i]
    if v > best_v
      best_v = v
      best_i = i
    end
    i += 1
  end
  best_i
end

pub def argmin(a: Array[Float64]) -> Int64
  n = a.size.to_int
  return -1 if n == 0
  best_i = 0
  best_v = a[0]
  i = 1
  while i < n
    v = a[i]
    if v < best_v
      best_v = v
      best_i = i
    end
    i += 1
  end
  best_i
end

# ============================================================
# ML Activations
# ============================================================

pub def sigmoid(x: Float64) -> Float64
  if x >= 0.0
    1.0 / (1.0 + Math.exp(-x))
  else
    ex = Math.exp(x)
    ex / (1.0 + ex)
  end
end

pub def relu(x: Float64) -> Float64
  if x > 0.0 then x else 0.0 end
end

pub def softmax(xs: Array[Float64]) -> Array[Float64]
  n = xs.size.to_int
  out = Array[Float64].with_capacity(n.to_u64)
  return out if n == 0

  max_v = xs[0]
  i = 1
  while i < n
    if xs[i] > max_v
      max_v = xs[i]
    end
    i += 1
  end

  sum_exp = 0.0
  i = 0
  while i < n
    ev = Math.exp(xs[i] - max_v)
    out.push!(ev)
    sum_exp += ev
    i += 1
  end

  if sum_exp > 0.0
    i = 0
    while i < n
      out[i] = out[i] / sum_exp
      i += 1
    end
  end
  out
end

# ============================================================
# Dense Row-Major Matrix
# ============================================================

pub struct Matrix
  rows: Int64
  cols: Int64
  data: Array[Float64]

  invariant @rows >= 0 && @cols >= 0
end

# Multiversioned native `f64x4` FMA kernels for Matrix.matvec & Matrix.matmul
#[multiversion("x86_64:avx2,fma", "aarch64:neon")]
def matvec_f64_kernel(data: Array[Float64], rows: Int64, cols: Int64, v: Array[Float64]) -> Array[Float64]
  out = Array[Float64].with_capacity(rows.to_u64)
  lim = simd4_limit(cols)
  pd = data.as_ptr
  pv = v.as_ptr
  r = 0
  while r < rows
    row_off = r * cols
    vacc = f64x4.splat(0.0)
    c = 0
    while c < lim
      va = f64x4.load(pd, (row_off + c) * 8)
      vb = f64x4.load(pv, c * 8)
      vacc = va.fma(vb, vacc)
      c += 4
    end
    acc = vacc.sum
    while c < cols
      acc += data[row_off + c] * v[c]
      c += 1
    end
    out.push!(acc)
    r += 1
  end
  out
end

#[multiversion("x86_64:avx2,fma", "aarch64:neon")]
def matmul_f64_kernel(a_data: Array[Float64], bt_data: Array[Float64], m: Int64, k_dim: Int64, n: Int64) -> Array[Float64]
  lim = simd4_limit(k_dim)
  out = Array[Float64].with_capacity((m * n).to_u64)
  pa = a_data.as_ptr
  pbt = bt_data.as_ptr
  i = 0
  while i < m
    row_a = i * k_dim
    j = 0
    while j < n
      row_bt = j * k_dim
      vacc = f64x4.splat(0.0)
      k = 0
      while k < lim
        va = f64x4.load(pa, (row_a + k) * 8)
        vb = f64x4.load(pbt, (row_bt + k) * 8)
        vacc = va.fma(vb, vacc)
        k += 4
      end
      acc = vacc.sum
      while k < k_dim
        acc += a_data[row_a + k] * bt_data[row_bt + k]
        k += 1
      end
      out.push!(acc)
      j += 1
    end
    i += 1
  end
  out
end

pub struct QrDecomp
  q: Matrix
  r: Matrix
end

impl Matrix
  pub def zeros(rows: Int64, cols: Int64) -> Matrix
    r = if rows < 0 then 0 else rows end
    c = if cols < 0 then 0 else cols end
    Matrix.new(rows: r, cols: c, data: zeros_vec(r * c))
  end

  pub def identity(n: Int64) -> Matrix
    sz = if n < 0 then 0 else n end
    d = zeros_vec(sz * sz)
    i = 0
    while i < sz
      d[i * sz + i] = 1.0
      i += 1
    end
    Matrix.new(rows: sz, cols: sz, data: d)
  end

  pub def from_data(rows: Int64, cols: Int64, data: Array[Float64]) -> Matrix
    r = if rows < 0 then 0 else rows end
    c = if cols < 0 then 0 else cols end
    total = r * c
    d = Array[Float64].with_capacity(total.to_u64)
    n = data.size.to_int
    i = 0
    while i < total
      if i < n
        d.push!(data[i])
      else
        d.push!(0.0)
      end
      i += 1
    end
    Matrix.new(rows: r, cols: c, data: d)
  end

  pub def from_rows(rows: Array[Array[Float64]]) -> Result[Matrix, ParseError]
    nr = rows.size.to_int
    if nr == 0
      return Ok(Matrix.zeros(0, 0))
    end
    nc = rows[0].size.to_int
    if nc == 0
      return Err(ParseError.simple("Matrix.from_rows: rows must be non-empty"))
    end
    d = Array[Float64].with_capacity((nr * nc).to_u64)
    r = 0
    while r < nr
      row = rows[r]
      if row.size.to_int != nc
        return Err(ParseError.at(r, "Matrix.from_rows: ragged row length mismatch"))
      end
      c = 0
      while c < nc
        d.push!(row[c])
        c += 1
      end
      r += 1
    end
    Ok(Matrix.new(rows: nr, cols: nc, data: d))
  end

  pub def get(r: Int64, c: Int64) -> Float64
    return 0.0 if r < 0 || r >= @rows || c < 0 || c >= @cols
    @data[r * @cols + c]
  end

  pub def set!(r: Int64, c: Int64, v: Float64)
    return if r < 0 || r >= @rows || c < 0 || c >= @cols
    @data[r * @cols + c] = v
  end

  pub def transpose -> Matrix
    return Matrix.zeros(0, 0) if @rows <= 0 || @cols <= 0
    total = @rows * @cols
    out = Array[Float64].with_capacity(total.to_u64)
    c = 0
    while c < @cols
      r = 0
      while r < @rows
        out.push!(@data[r * @cols + c])
        r += 1
      end
      c += 1
    end
    Matrix.new(rows: @cols, cols: @rows, data: out)
  end

  pub def trace -> Float64
    lim = if @rows < @cols then @rows else @cols end
    acc = 0.0
    i = 0
    while i < lim
      acc += @data[i * @cols + i]
      i += 1
    end
    acc
  end

  pub def frobenius_norm -> Float64
    l2_norm(@data)
  end

  pub def det_2x2 -> Float64
    return 0.0 if @rows != 2 || @cols != 2
    @data[0] * @data[3] - @data[1] * @data[2]
  end

  pub def det_3x3 -> Float64
    return 0.0 if @rows != 3 || @cols != 3
    a = @data[0]
    b = @data[1]
    c = @data[2]
    d = @data[3]
    e = @data[4]
    f = @data[5]
    g = @data[6]
    h = @data[7]
    k = @data[8]
    a * (e * k - f * h) - b * (d * k - f * g) + c * (d * h - e * g)
  end

  pub def scale(s: Float64) -> Matrix
    return Matrix.zeros(0, 0) if @rows <= 0 || @cols <= 0
    Matrix.new(rows: @rows, cols: @cols, data: vec_scale(@data, s))
  end

  pub def add(other: Matrix) -> Result[Matrix, ParseError]
    if @rows != other.rows || @cols != other.cols || @rows <= 0 || @cols <= 0
      return Err(ParseError.simple("Matrix.add: dimension mismatch"))
    end
    Ok(Matrix.new(rows: @rows, cols: @cols, data: vec_add(@data, other.data)))
  end

  pub def sub(other: Matrix) -> Result[Matrix, ParseError]
    if @rows != other.rows || @cols != other.cols || @rows <= 0 || @cols <= 0
      return Err(ParseError.simple("Matrix.sub: dimension mismatch"))
    end
    Ok(Matrix.new(rows: @rows, cols: @cols, data: vec_sub(@data, other.data)))
  end

  # 4-wide native LLVM SIMD (`f64x4` FMA + multiversion AVX2/FMA/NEON) matrix-vector product
  pub def matvec(v: Array[Float64]) -> Result[Array[Float64], ParseError]
    if @rows <= 0 || @cols <= 0 || v.size.to_int != @cols
      return Err(ParseError.simple("Matrix.matvec: dimension mismatch"))
    end
    Ok(matvec_f64_kernel(@data, @rows, @cols, v))
  end

  # Cache-friendly transposed B + 4-wide native LLVM SIMD (`f64x4` FMA + multiversion AVX2/FMA/NEON) matrix multiplication
  pub def matmul(other: Matrix) -> Result[Matrix, ParseError]
    if @cols != other.rows || @cols <= 0 || @rows <= 0 || other.cols <= 0
      return Err(ParseError.simple("Matrix.matmul: incompatible matrix dimensions"))
    end
    bt = other.transpose
    out = matmul_f64_kernel(@data, bt.data, @rows, @cols, other.cols)
    Ok(Matrix.new(rows: @rows, cols: other.cols, data: out))
  end

  pub def solve_2x2(b: Array[Float64]) -> Result[Array[Float64], ParseError]
    if @rows != 2 || @cols != 2
      return Err(ParseError.simple("Matrix.solve_2x2 requires a 2x2 matrix"))
    end
    if b.size.to_int != 2
      return Err(ParseError.simple("Matrix.solve_2x2 requires RHS vector of length 2"))
    end
    d = self.det_2x2
    if Math.abs(d) < 0.000000000001
      return Err(ParseError.simple("singular 2x2 matrix"))
    end
    x0 = (@data[3] * b[0] - @data[1] * b[1]) / d
    x1 = (@data[0] * b[1] - @data[2] * b[0]) / d
    out = Array[Float64].with_capacity(2_u64)
    out.push!(x0)
    out.push!(x1)
    Ok(out)
  end
end

# ============================================================
# Module-Level Matrix Operations & Decompositions
# ============================================================

pub def matmul(a: Matrix, b: Matrix) -> Result[Matrix, ParseError]
  a.matmul(b)
end

pub def matvec(m: Matrix, v: Array[Float64]) -> Result[Array[Float64], ParseError]
  m.matvec(v)
end

pub def trace(m: Matrix) -> Float64
  m.trace
end

pub def det_2x2(m: Matrix) -> Float64
  m.det_2x2
end

pub def det_3x3(m: Matrix) -> Float64
  m.det_3x3
end

pub def solve_2x2(m: Matrix, b: Array[Float64]) -> Result[Array[Float64], ParseError]
  m.solve_2x2(b)
end

# Gaussian elimination with partial pivoting solving A * x = b
pub def lu_solve(a: Matrix, b: Array[Float64]) -> Result[Array[Float64], ParseError]
  n = a.rows
  if n <= 0 || a.cols != n
    return Err(ParseError.simple("lu_solve requires a non-empty square matrix"))
  end
  if b.size.to_int != n
    return Err(ParseError.simple("lu_solve RHS vector length mismatch"))
  end

  u = Array[Float64].with_capacity((n * n).to_u64)
  i = 0
  while i < n * n
    u.push!(a.data[i])
    i += 1
  end
  rhs = Array[Float64].with_capacity(n.to_u64)
  i = 0
  while i < n
    rhs.push!(b[i])
    i += 1
  end

  k = 0
  while k < n
    piv_row = k
    piv_abs = Math.abs(u[k * n + k])
    r = k + 1
    while r < n
      cand = Math.abs(u[r * n + k])
      if cand > piv_abs
        piv_abs = cand
        piv_row = r
      end
      r += 1
    end
    if piv_abs < 0.000000000001
      return Err(ParseError.simple("singular matrix in lu_solve"))
    end
    if piv_row != k
      c = k
      while c < n
        tmp = u[k * n + c]
        u[k * n + c] = u[piv_row * n + c]
        u[piv_row * n + c] = tmp
        c += 1
      end
      tb = rhs[k]
      rhs[k] = rhs[piv_row]
      rhs[piv_row] = tb
    end

    piv = u[k * n + k]
    r = k + 1
    while r < n
      factor = u[r * n + k] / piv
      u[r * n + k] = 0.0
      c = k + 1
      while c < n
        u[r * n + c] = u[r * n + c] - factor * u[k * n + c]
        c += 1
      end
      rhs[r] = rhs[r] - factor * rhs[k]
      r += 1
    end
    k += 1
  end

  x = zeros_vec(n)
  i = n - 1
  while i >= 0
    s = rhs[i]
    c = i + 1
    while c < n
      s -= u[i * n + c] * x[c]
      c += 1
    end
    x[i] = s / u[i * n + i]
    i -= 1
  end
  Ok(x)
end

# General NxN determinant via LU elimination with partial pivoting
pub def det(a: Matrix) -> Float64
  n = a.rows
  return 0.0 if n <= 0 || a.cols != n
  return a.data[0] if n == 1
  return a.det_2x2 if n == 2
  return a.det_3x3 if n == 3

  u = Array[Float64].with_capacity((n * n).to_u64)
  i = 0
  while i < n * n
    u.push!(a.data[i])
    i += 1
  end

  d = 1.0
  k = 0
  while k < n
    piv_row = k
    piv_abs = Math.abs(u[k * n + k])
    r = k + 1
    while r < n
      cand = Math.abs(u[r * n + k])
      if cand > piv_abs
        piv_abs = cand
        piv_row = r
      end
      r += 1
    end
    return 0.0 if piv_abs < 0.000000000000001
    if piv_row != k
      d = -d
      c = k
      while c < n
        tmp = u[k * n + c]
        u[k * n + c] = u[piv_row * n + c]
        u[piv_row * n + c] = tmp
        c += 1
      end
    end
    piv = u[k * n + k]
    d = d * piv
    r = k + 1
    while r < n
      factor = u[r * n + k] / piv
      c = k + 1
      while c < n
        u[r * n + c] = u[r * n + c] - factor * u[k * n + c]
        c += 1
      end
      r += 1
    end
    k += 1
  end
  d
end

# General NxN matrix inverse via Gauss-Jordan elimination with partial pivoting
pub def inverse(a: Matrix) -> Result[Matrix, ParseError]
  n = a.rows
  if n <= 0 || a.cols != n
    return Err(ParseError.simple("inverse requires a non-empty square matrix"))
  end

  cols2 = n * 2
  aug = zeros_vec(n * cols2)
  r = 0
  while r < n
    c = 0
    while c < n
      aug[r * cols2 + c] = a.data[r * n + c]
      c += 1
    end
    aug[r * cols2 + n + r] = 1.0
    r += 1
  end

  k = 0
  while k < n
    piv_row = k
    piv_abs = Math.abs(aug[k * cols2 + k])
    r = k + 1
    while r < n
      cand = Math.abs(aug[r * cols2 + k])
      if cand > piv_abs
        piv_abs = cand
        piv_row = r
      end
      r += 1
    end
    if piv_abs < 0.000000000001
      return Err(ParseError.simple("singular matrix in inverse"))
    end
    if piv_row != k
      c = 0
      while c < cols2
        tmp = aug[k * cols2 + c]
        aug[k * cols2 + c] = aug[piv_row * cols2 + c]
        aug[piv_row * cols2 + c] = tmp
        c += 1
      end
    end

    inv_piv = 1.0 / aug[k * cols2 + k]
    c = 0
    while c < cols2
      aug[k * cols2 + c] = aug[k * cols2 + c] * inv_piv
      c += 1
    end

    r = 0
    while r < n
      if r != k
        factor = aug[r * cols2 + k]
        if factor != 0.0
          c = 0
          while c < cols2
            aug[r * cols2 + c] = aug[r * cols2 + c] - factor * aug[k * cols2 + c]
            c += 1
          end
        end
      end
      r += 1
    end
    k += 1
  end

  inv_data = Array[Float64].with_capacity((n * n).to_u64)
  r = 0
  while r < n
    c = 0
    while c < n
      inv_data.push!(aug[r * cols2 + n + c])
      c += 1
    end
    r += 1
  end
  Ok(Matrix.new(rows: n, cols: n, data: inv_data))
end

# Thin QR decomposition (A = Q * R) via Modified Gram-Schmidt for m >= n
pub def qr_decomp(a: Matrix) -> Result[QrDecomp, ParseError]
  m = a.rows
  n = a.cols
  if m <= 0 || n <= 0 || m < n
    return Err(ParseError.simple("qr_decomp requires m >= n > 0"))
  end

  q_data = Array[Float64].with_capacity((m * n).to_u64)
  i = 0
  while i < m * n
    q_data.push!(a.data[i])
    i += 1
  end
  r_data = zeros_vec(n * n)

  k = 0
  while k < n
    norm_sq = 0.0
    row = 0
    while row < m
      v = q_data[row * n + k]
      norm_sq += v * v
      row += 1
    end
    rkk = Math.sqrt(norm_sq)
    if rkk < 0.000000000001
      return Err(ParseError.simple("rank-deficient matrix in qr_decomp"))
    end
    r_data[k * n + k] = rkk
    row = 0
    while row < m
      q_data[row * n + k] = q_data[row * n + k] / rkk
      row += 1
    end

    j = k + 1
    while j < n
      dsum = 0.0
      row = 0
      while row < m
        dsum += q_data[row * n + k] * q_data[row * n + j]
        row += 1
      end
      r_data[k * n + j] = dsum
      row = 0
      while row < m
        q_data[row * n + j] = q_data[row * n + j] - dsum * q_data[row * n + k]
        row += 1
      end
      j += 1
    end
    k += 1
  end

  Ok(QrDecomp.new(
    q: Matrix.new(rows: m, cols: n, data: q_data),
    r: Matrix.new(rows: n, cols: n, data: r_data)
  ))
end

# Cholesky decomposition (A = L * L^T) for symmetric positive-definite matrices
pub def cholesky(a: Matrix) -> Result[Matrix, ParseError]
  n = a.rows
  if n <= 0 || a.cols != n
    return Err(ParseError.simple("cholesky requires a non-empty square matrix"))
  end
  l = zeros_vec(n * n)
  i = 0
  while i < n
    j = 0
    while j <= i
      s = 0.0
      k = 0
      while k < j
        s += l[i * n + k] * l[j * n + k]
        k += 1
      end
      if i == j
        diag = a.data[i * n + i] - s
        if diag <= 0.0
          return Err(ParseError.simple("matrix is not positive definite in cholesky"))
        end
        l[i * n + j] = Math.sqrt(diag)
      else
        l[i * n + j] = (a.data[i * n + j] - s) / l[j * n + j]
      end
      j += 1
    end
    i += 1
  end
  Ok(Matrix.new(rows: n, cols: n, data: l))
end

# ============================================================
# Radix-2 Fast Fourier Transform (FFT / IFFT over Array[Complex])
# ============================================================

def is_pow2_i64?(n: Int64) -> Bool
  n > 0 && ((n.to_u64 & (n.to_u64 - 1_u64)) == 0_u64)
end

def fft_core(xs: Array[Complex], inverse_flag: Bool) -> Array[Complex]
  n = xs.size.to_int
  return Array[Complex].new if n == 0

  if !is_pow2_i64?(n)
    out = Array[Complex].with_capacity(n.to_u64)
    sign = if inverse_flag then 1.0 else -1.0 end
    scale = if inverse_flag then 1.0 / n.to_f64 else 1.0 end
    k = 0
    while k < n
      acc_re = 0.0
      acc_im = 0.0
      j = 0
      while j < n
        angle = sign * math.TAU() * (k * j).to_f64 / n.to_f64
        w = Complex.from_polar(1.0, angle)
        prod = xs[j].mul(w)
        acc_re += prod.re
        acc_im += prod.im
        j += 1
      end
      out.push!(Complex.new(re: acc_re * scale, im: acc_im * scale))
      k += 1
    end
    return out
  end

  a = Array[Complex].with_capacity(n.to_u64)
  i = 0
  while i < n
    a.push!(xs[i])
    i += 1
  end

  j = 0
  i = 1
  while i < n
    bit = n / 2
    while j >= bit
      j -= bit
      bit = bit / 2
    end
    j += bit
    if i < j
      tmp = a[i]
      a[i] = a[j]
      a[j] = tmp
    end
    i += 1
  end

  sign = if inverse_flag then 1.0 else -1.0 end
  len = 2
  while len <= n
    half = len / 2
    ang = sign * math.TAU() / len.to_f64
    wlen = Complex.from_polar(1.0, ang)
    i = 0
    while i < n
      w = Complex.one
      k = 0
      while k < half
        u = a[i + k]
        v = a[i + k + half].mul(w)
        a[i + k] = u.add(v)
        a[i + k + half] = u.sub(v)
        w = w.mul(wlen)
        k += 1
      end
      i += len
    end
    len = len * 2
  end

  if inverse_flag
    inv_n = 1.0 / n.to_f64
    i = 0
    while i < n
      a[i] = a[i].scale(inv_n)
      i += 1
    end
  end
  a
end

pub def fft(xs: Array[Complex]) -> Array[Complex]
  fft_core(xs, false)
end

pub def ifft(xs: Array[Complex]) -> Array[Complex]
  fft_core(xs, true)
end
