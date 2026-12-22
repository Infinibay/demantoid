# Demantoid Standard Library — Parallel Reductions & Verified Chunk Partitioning
# Uses structured `task_scope` OS threads for large arrays with automatic sequential fallback.

module StdPar

extern_spec("dm_rt")
  def dm_rt_par_num_threads -> Int64 as "dm_rt_par_num_threads"
end

# ============================================================================
# Lean 4 Verified Chunk Partitioning Kernels
# ============================================================================

pub verified total def par_chunk_bounds(total: Int64, start: Int64, chunk_size: Int64) -> res: Int64
  requires total >= 0 && start >= 0 && start <= total && chunk_size > 0 && start <= Int64::MAX - chunk_size
  ensures  res >= start && res <= total && res - start <= chunk_size

  cand = start + chunk_size
  if cand > total
    total
  else
    cand
  end
end

pub verified total def par_clamp_threads(req: Int64) -> res: Int64
  ensures res >= 1 && res <= 64

  if req < 1
    1
  else
    if req > 64
      64
    else
      req
    end
  end
end

# ============================================================================
# Parallelism Introspection & Range Helpers
# ============================================================================

pub def par_num_threads -> Int64
  n = trusted(reason: "dm_rt_par_num_threads returns configured OS thread concurrency count") do
    dm_rt.dm_rt_par_num_threads
  end
  par_clamp_threads(n)
end

pub def par_chunk_range(total: Int64, num_chunks: Int64, idx: Int64) -> (Int64, Int64)
  return (0, 0) if total <= 0 || num_chunks <= 0 || idx < 0 || idx >= num_chunks
  base = total / num_chunks
  rem = total % num_chunks
  lo = idx * base + (if idx < rem then idx else rem end)
  len = base + (if idx < rem then 1 else 0 end)
  (lo, lo + len)
end

# ============================================================================
# Internal Sequential Chunk Workers
# ============================================================================

def par_sum_i64_slice(arr: Array[Int64], lo: Int64, hi: Int64) -> Int64
  acc = 0
  i = lo
  while i < hi
    acc += arr[i]
    i += 1
  end
  acc
end

def par_sum_f64_slice(arr: Array[Float64], lo: Int64, hi: Int64) -> Float64
  acc = 0.0
  i = lo
  while i < hi
    acc += arr[i]
    i += 1
  end
  acc
end

def par_dot_f64_slice(a: Array[Float64], b: Array[Float64], lo: Int64, hi: Int64) -> Float64
  acc = 0.0
  i = lo
  while i < hi
    acc += a[i] * b[i]
    i += 1
  end
  acc
end

def par_min_i64_slice(arr: Array[Int64], lo: Int64, hi: Int64) -> Int64
  best = arr[lo]
  i = lo + 1
  while i < hi
    v = arr[i]
    if v < best
      best = v
    end
    i += 1
  end
  best
end

def par_max_i64_slice(arr: Array[Int64], lo: Int64, hi: Int64) -> Int64
  best = arr[lo]
  i = lo + 1
  while i < hi
    v = arr[i]
    if v > best
      best = v
    end
    i += 1
  end
  best
end

# ============================================================================
# Public Parallel Array Reductions (4-way `task_scope` for N >= 4096)
# ============================================================================

pub def par_sum_i64(arr: Array[Int64]) -> Int64
  n = arr.size.to_int
  return 0 if n == 0
  if n < 4096 || par_num_threads < 2
    return par_sum_i64_slice(arr, 0, n)
  end
  c0 = n / 4
  c1 = n / 2
  c2 = (n * 3) / 4
  task_scope do |s|
    t0 = s.spawn { par_sum_i64_slice(arr, 0, c0) }
    t1 = s.spawn { par_sum_i64_slice(arr, c0, c1) }
    t2 = s.spawn { par_sum_i64_slice(arr, c1, c2) }
    r3 = par_sum_i64_slice(arr, c2, n)
    t0.join + t1.join + t2.join + r3
  end
end

pub def par_sum_f64(arr: Array[Float64]) -> Float64
  n = arr.size.to_int
  return 0.0 if n == 0
  if n < 4096 || par_num_threads < 2
    return par_sum_f64_slice(arr, 0, n)
  end
  c0 = n / 4
  c1 = n / 2
  c2 = (n * 3) / 4
  task_scope do |s|
    t0 = s.spawn { par_sum_f64_slice(arr, 0, c0) }
    t1 = s.spawn { par_sum_f64_slice(arr, c0, c1) }
    t2 = s.spawn { par_sum_f64_slice(arr, c1, c2) }
    r3 = par_sum_f64_slice(arr, c2, n)
    (t0.join + t1.join) + (t2.join + r3)
  end
end

pub def par_dot_f64(a: Array[Float64], b: Array[Float64]) -> Float64
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  return 0.0 if n == 0
  if n < 4096 || par_num_threads < 2
    return par_dot_f64_slice(a, b, 0, n)
  end
  c0 = n / 4
  c1 = n / 2
  c2 = (n * 3) / 4
  task_scope do |s|
    t0 = s.spawn { par_dot_f64_slice(a, b, 0, c0) }
    t1 = s.spawn { par_dot_f64_slice(a, b, c0, c1) }
    t2 = s.spawn { par_dot_f64_slice(a, b, c1, c2) }
    r3 = par_dot_f64_slice(a, b, c2, n)
    (t0.join + t1.join) + (t2.join + r3)
  end
end

pub def par_min_i64(arr: Array[Int64]) -> Option[Int64]
  n = arr.size.to_int
  return None if n == 0
  if n < 4096 || par_num_threads < 2
    return Some(par_min_i64_slice(arr, 0, n))
  end
  c0 = n / 4
  c1 = n / 2
  c2 = (n * 3) / 4
  m = task_scope do |s|
    t0 = s.spawn { par_min_i64_slice(arr, 0, c0) }
    t1 = s.spawn { par_min_i64_slice(arr, c0, c1) }
    t2 = s.spawn { par_min_i64_slice(arr, c1, c2) }
    r3 = par_min_i64_slice(arr, c2, n)
    r0 = t0.join
    r1 = t1.join
    r2 = t2.join
    m01 = if r0 < r1 then r0 else r1 end
    m23 = if r2 < r3 then r2 else r3 end
    if m01 < m23 then m01 else m23 end
  end
  Some(m)
end

pub def par_max_i64(arr: Array[Int64]) -> Option[Int64]
  n = arr.size.to_int
  return None if n == 0
  if n < 4096 || par_num_threads < 2
    return Some(par_max_i64_slice(arr, 0, n))
  end
  c0 = n / 4
  c1 = n / 2
  c2 = (n * 3) / 4
  m = task_scope do |s|
    t0 = s.spawn { par_max_i64_slice(arr, 0, c0) }
    t1 = s.spawn { par_max_i64_slice(arr, c0, c1) }
    t2 = s.spawn { par_max_i64_slice(arr, c1, c2) }
    r3 = par_max_i64_slice(arr, c2, n)
    r0 = t0.join
    r1 = t1.join
    r2 = t2.join
    m01 = if r0 > r1 then r0 else r1 end
    m23 = if r2 > r3 then r2 else r3 end
    if m01 > m23 then m01 else m23 end
  end
  Some(m)
end
