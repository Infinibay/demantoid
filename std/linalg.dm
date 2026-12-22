# Demantoid Standard Library — Linear Algebra & ML Primitives (Verified Indexing, Vectors & Matrix)

module StdLinalg
import std.math
import std.complex

# === Verified Index & Shape Kernels (Lean 4 Proved) ===

pub verified total def mat_index(r: Int64, c: Int64, rows: Int64, cols: Int64) -> res: Int64
  requires rows > 0 && cols > 0 && r >= 0 && r < rows && c >= 0 && c < cols
  ensures  res == r * cols + c
  ensures  r == 0 ==> (res >= 0 && res < cols)

  r * cols + c
end

pub verified total def mat_transpose_index(r: Int64, c: Int64, rows: Int64, cols: Int64) -> res: Int64
  requires rows > 0 && cols > 0 && r >= 0 && r < rows && c >= 0 && c < cols
  ensures  res == c * rows + r
  ensures  c == 0 ==> (res >= 0 && res < rows)

  c * rows + r
end

pub verified total def mat_total_elems(rows: Int64, cols: Int64) -> res: Int64
  requires rows >= 0 && cols >= 0
  ensures  res == rows * cols
  ensures  (rows == 0 || cols == 0) ==> res == 0

  rows * cols
end

pub verified total def mat_can_mul?(a_cols: Int64, b_rows: Int64) -> res: Bool
  ensures res == (a_cols == b_rows && a_cols > 0)

  a_cols == b_rows && a_cols > 0
end

# === Vector Operations (Array[Float64]) ===

pub def vec_zeros(n: Int64) -> Array[Float64]
  return Array[Float64].new if n <= 0
  out = Array[Float64].with_capacity(n)
  i = 0
  while i < n
    out.push!(0.0)
    i += 1
  end
  out
end

pub def vec_dot(a: Array[Float64], b: Array[Float64]) -> Float64
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  acc = 0.0
  i = 0
  while i < n
    acc += a[i] * b[i]
    i += 1
  end
  acc
end

pub def vec_norm_l1(a: Array[Float64]) -> Float64
  n = a.size.to_int
  acc = 0.0
  i = 0
  while i < n
    acc += Math.abs(a[i])
    i += 1
  end
  acc
end

pub def vec_norm_l2(a: Array[Float64]) -> Float64
  n = a.size.to_int
  acc = 0.0
  i = 0
  while i < n
    v = a[i]
    acc += v * v
    i += 1
  end
  Math.sqrt(acc)
end

pub def vec_normalize(a: Array[Float64]) -> Array[Float64]
  n = a.size.to_int
  out = Array[Float64].with_capacity(n)
  norm = vec_norm_l2(a)
  i = 0
  while i < n
    if norm == 0.0
      out.push!(0.0)
    else
      out.push!(a[i] / norm)
    end
    i += 1
  end
  out
end

pub def vec_add(a: Array[Float64], b: Array[Float64]) -> Array[Float64]
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  out = Array[Float64].with_capacity(n)
  i = 0
  while i < n
    out.push!(a[i] + b[i])
    i += 1
  end
  out
end

pub def vec_sub(a: Array[Float64], b: Array[Float64]) -> Array[Float64]
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  out = Array[Float64].with_capacity(n)
  i = 0
  while i < n
    out.push!(a[i] - b[i])
    i += 1
  end
  out
end

pub def vec_scale(a: Array[Float64], s: Float64) -> Array[Float64]
  n = a.size.to_int
  out = Array[Float64].with_capacity(n)
  i = 0
  while i < n
    out.push!(a[i] * s)
    i += 1
  end
  out
end

pub def vec_cosine_sim(a: Array[Float64], b: Array[Float64]) -> Float64
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  return 0.0 if n == 0

  dot = 0.0
  na2 = 0.0
  nb2 = 0.0
  i = 0
  while i < n
    va = a[i]
    vb = b[i]
    dot += va * vb
    na2 += va * va
    nb2 += vb * vb
    i += 1
  end
  denom = Math.sqrt(na2) * Math.sqrt(nb2)
  return 0.0 if denom == 0.0
  dot / denom
end

pub def vec_euclidean_dist(a: Array[Float64], b: Array[Float64]) -> Float64
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  acc = 0.0
  i = 0
  while i < n
    d = a[i] - b[i]
    acc += d * d
    i += 1
  end
  Math.sqrt(acc)
end

pub def vec_argmax(a: Array[Float64]) -> Int64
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

pub def vec_argmin(a: Array[Float64]) -> Int64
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

# === ML Activations ===

pub def ml_sigmoid(x: Float64) -> Float64
  if x >= 0.0
    1.0 / (1.0 + Math.exp(-x))
  else
    ex = Math.exp(x)
    ex / (1.0 + ex)
  end
end

pub def ml_relu(x: Float64) -> Float64
  if x > 0.0 then x else 0.0 end
end

pub def vec_softmax(xs: Array[Float64]) -> Array[Float64]
  n = xs.size.to_int
  out = Array[Float64].with_capacity(n)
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

# === Dense Row-Major Matrix ===

pub struct Matrix
  rows: Int64
  cols: Int64
  data: Array[Float64]
end

impl Matrix
  pub def zeros(rows: Int64, cols: Int64) -> Matrix
    r = if rows < 0 then 0 else rows end
    c = if cols < 0 then 0 else cols end
    total = mat_total_elems(r, c)
    Matrix.new(rows: r, cols: c, data: vec_zeros(total))
  end

  pub def identity(n: Int64) -> Matrix
    sz = if n < 0 then 0 else n end
    d = vec_zeros(mat_total_elems(sz, sz))
    i = 0
    while i < sz
      d[mat_index(i, i, sz, sz)] = 1.0
      i += 1
    end
    Matrix.new(rows: sz, cols: sz, data: d)
  end

  pub def from_data(rows: Int64, cols: Int64, data: Array[Float64]) -> Matrix
    r = if rows < 0 then 0 else rows end
    c = if cols < 0 then 0 else cols end
    total = mat_total_elems(r, c)
    d = Array[Float64].with_capacity(total)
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

  pub def at(r: Int64, c: Int64) -> Float64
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
    out = Array[Float64].with_capacity(total)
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
    vec_norm_l2(@data)
  end
end

pub def mat_add(a: Matrix, b: Matrix) -> Matrix
  if a.rows != b.rows || a.cols != b.cols || a.rows <= 0 || a.cols <= 0
    return Matrix.zeros(0, 0)
  end
  total = mat_total_elems(a.rows, a.cols)
  out = Array[Float64].with_capacity(total)
  i = 0
  while i < total
    out.push!(a.data[i] + b.data[i])
    i += 1
  end
  Matrix.new(rows: a.rows, cols: a.cols, data: out)
end

pub def mat_scale(a: Matrix, s: Float64) -> Matrix
  if a.rows <= 0 || a.cols <= 0
    return Matrix.zeros(0, 0)
  end
  total = mat_total_elems(a.rows, a.cols)
  out = Array[Float64].with_capacity(total)
  i = 0
  while i < total
    out.push!(a.data[i] * s)
    i += 1
  end
  Matrix.new(rows: a.rows, cols: a.cols, data: out)
end

pub def mat_vec_mul(m: Matrix, v: Array[Float64]) -> Array[Float64]
  return Array[Float64].new if m.rows <= 0 || m.cols <= 0 || v.size.to_int < m.cols
  out = Array[Float64].with_capacity(m.rows)
  r = 0
  while r < m.rows
    row_off = r * m.cols
    acc = 0.0
    c = 0
    while c < m.cols
      acc += m.data[row_off + c] * v[c]
      c += 1
    end
    out.push!(acc)
    r += 1
  end
  out
end

# Cache-friendly dense matrix multiplication:
# For >= 8x8 matrices, transposes B into contiguous L1-hot rows and runs a 4x-unrolled
# register-accumulated inner dot product (eliminates per-k output array loads/stores!).
pub def matmul(a: Matrix, b: Matrix) -> Matrix
  if a.cols != b.rows || a.cols <= 0 || a.rows <= 0 || b.cols <= 0
    return Matrix.zeros(0, 0)
  end
  m = a.rows
  k_dim = a.cols
  n = b.cols

  if m >= 8 && n >= 8
    bt = b.transpose
    out = Array[Float64].with_capacity(m * n)
    i = 0
    while i < m
      row_a = i * k_dim
      j = 0
      while j < n
        row_bt = j * k_dim
        acc0 = 0.0
        acc1 = 0.0
        k = 0
        while k + 4 <= k_dim
          acc0 += a.data[row_a + k] * bt.data[row_bt + k] + a.data[row_a + k + 1] * bt.data[row_bt + k + 1]
          acc1 += a.data[row_a + k + 2] * bt.data[row_bt + k + 2] + a.data[row_a + k + 3] * bt.data[row_bt + k + 3]
          k += 4
        end
        acc = acc0 + acc1
        while k < k_dim
          acc += a.data[row_a + k] * bt.data[row_bt + k]
          k += 1
        end
        out.push!(acc)
        j += 1
      end
      i += 1
    end
    return Matrix.new(rows: m, cols: n, data: out)
  end

  out = vec_zeros(m * n)
  i = 0
  while i < m
    row_a = i * k_dim
    row_out = i * n
    k = 0
    while k < k_dim
      aik = a.data[row_a + k]
      if aik != 0.0
        row_b = k * n
        j = 0
        while j < n
          out[row_out + j] = out[row_out + j] + aik * b.data[row_b + j]
          j += 1
        end
      end
      k += 1
    end
    i += 1
  end

  Matrix.new(rows: m, cols: n, data: out)
end

pub def mat_det_2x2(m: Matrix) -> Float64
  return 0.0 if m.rows != 2 || m.cols != 2
  m.data[0] * m.data[3] - m.data[1] * m.data[2]
end

pub def mat_det_3x3(m: Matrix) -> Float64
  return 0.0 if m.rows != 3 || m.cols != 3
  a = m.data[0]
  b = m.data[1]
  c = m.data[2]
  d = m.data[3]
  e = m.data[4]
  f = m.data[5]
  g = m.data[6]
  h = m.data[7]
  k = m.data[8]
  a * (e * k - f * h) - b * (d * k - f * g) + c * (d * h - e * g)
end

# === Advanced Dense Linear Algebra (mat_sub, LU Solve, General Det, Inverse, QR, Cholesky) ===

pub def mat_sub(a: Matrix, b: Matrix) -> Matrix
  if a.rows != b.rows || a.cols != b.cols || a.rows <= 0 || a.cols <= 0
    return Matrix.zeros(0, 0)
  end
  total = mat_total_elems(a.rows, a.cols)
  out = Array[Float64].with_capacity(total)
  i = 0
  while i < total
    out.push!(a.data[i] - b.data[i])
    i += 1
  end
  Matrix.new(rows: a.rows, cols: a.cols, data: out)
end

# Gaussian elimination with partial pivoting solving A * x = b
pub def mat_lu_solve(a: Matrix, b: Array[Float64]) -> Result[Array[Float64], String]
  n = a.rows
  if n <= 0 || a.cols != n
    return Err("mat_lu_solve requires a non-empty square matrix")
  end
  if b.size.to_int != n
    return Err("mat_lu_solve RHS vector length mismatch")
  end

  # Copy A and b into working buffers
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

  # Forward elimination with partial pivoting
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
      return Err("singular matrix in mat_lu_solve")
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

  # Back substitution
  x = vec_zeros(n)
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
pub def mat_det(a: Matrix) -> Float64
  n = a.rows
  return 0.0 if n <= 0 || a.cols != n
  return a.data[0] if n == 1
  return mat_det_2x2(a) if n == 2
  return mat_det_3x3(a) if n == 3

  u = Array[Float64].with_capacity((n * n).to_u64)
  i = 0
  while i < n * n
    u.push!(a.data[i])
    i += 1
  end

  det = 1.0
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
      det = -det
      c = k
      while c < n
        tmp = u[k * n + c]
        u[k * n + c] = u[piv_row * n + c]
        u[piv_row * n + c] = tmp
        c += 1
      end
    end
    piv = u[k * n + k]
    det = det * piv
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
  det
end

# General NxN matrix inverse via Gauss-Jordan elimination with partial pivoting
pub def mat_inverse(a: Matrix) -> Result[Matrix, String]
  n = a.rows
  if n <= 0 || a.cols != n
    return Err("mat_inverse requires a non-empty square matrix")
  end

  # Augmented matrix [A | I] of shape n x (2*n)
  cols2 = n * 2
  aug = vec_zeros(n * cols2)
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
      return Err("singular matrix in mat_inverse")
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

pub struct QrDecomp
  q: Matrix
  r: Matrix
end

# Thin QR decomposition (A = Q * R) via Modified Gram-Schmidt for m >= n
pub def mat_qr_decomp(a: Matrix) -> Result[QrDecomp, String]
  m = a.rows
  n = a.cols
  if m <= 0 || n <= 0 || m < n
    return Err("mat_qr_decomp requires m >= n > 0")
  end

  q_data = Array[Float64].with_capacity((m * n).to_u64)
  i = 0
  while i < m * n
    q_data.push!(a.data[i])
    i += 1
  end
  r_data = vec_zeros(n * n)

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
      return Err("rank-deficient matrix in mat_qr_decomp")
    end
    r_data[k * n + k] = rkk
    row = 0
    while row < m
      q_data[row * n + k] = q_data[row * n + k] / rkk
      row += 1
    end

    j = k + 1
    while j < n
      dot = 0.0
      row = 0
      while row < m
        dot += q_data[row * n + k] * q_data[row * n + j]
        row += 1
      end
      r_data[k * n + j] = dot
      row = 0
      while row < m
        q_data[row * n + j] = q_data[row * n + j] - dot * q_data[row * n + k]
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
pub def mat_cholesky(a: Matrix) -> Result[Matrix, String]
  n = a.rows
  if n <= 0 || a.cols != n
    return Err("mat_cholesky requires a non-empty square matrix")
  end
  l = vec_zeros(n * n)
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
          return Err("matrix is not positive definite in mat_cholesky")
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

# === Radix-2 Fast Fourier Transform (FFT / IFFT over Array[Complex]) ===

def linalg_is_pow2_i64?(n: Int64) -> Bool
  n > 0 && ((n.to_u64 & (n.to_u64 - 1_u64)) == 0_u64)
end

def linalg_fft_core(xs: Array[Complex], inverse: Bool) -> Array[Complex]
  n = xs.size.to_int
  return Array[Complex].new if n == 0

  # Fallback exact O(N^2) DFT for non-power-of-two lengths
  if !linalg_is_pow2_i64?(n)
    out = Array[Complex].with_capacity(n.to_u64)
    sign = if inverse then 1.0 else -1.0 end
    scale = if inverse then 1.0 / n.to_f64 else 1.0 end
    k = 0
    while k < n
      acc_re = 0.0
      acc_im = 0.0
      j = 0
      while j < n
        angle = sign * 2.0 * math_pi * (k * j).to_f64 / n.to_f64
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

  # Copy into working array
  a = Array[Complex].with_capacity(n.to_u64)
  i = 0
  while i < n
    a.push!(xs[i])
    i += 1
  end

  # Bit-reversal permutation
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

  # Iterative Cooley-Tukey butterflies
  sign = if inverse then 1.0 else -1.0 end
  len = 2
  while len <= n
    half = len / 2
    ang = sign * 2.0 * math_pi / len.to_f64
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

  if inverse
    inv_n = 1.0 / n.to_f64
    i = 0
    while i < n
      a[i] = a[i].scale(inv_n)
      i += 1
    end
  end
  a
end

pub def cplx_fft(xs: Array[Complex]) -> Array[Complex]
  linalg_fft_core(xs, false)
end

pub def cplx_ifft(xs: Array[Complex]) -> Array[Complex]
  linalg_fft_core(xs, true)
end
