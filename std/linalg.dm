# Demantoid Standard Library — Linear Algebra & ML Primitives (Verified Indexing, Vectors & Matrix)

module StdLinalg
import std.math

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
