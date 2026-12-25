# Demantoid Standard Library — Parallel Reductions & Verified Chunk Partitioning
# Uses structured `task_scope` OS threads for large arrays with automatic sequential fallback.

module StdSyncPar

extern_spec("dm_rt")
  def dm_rt_par_num_threads -> res: Int64 as "dm_rt_par_num_threads"
    ensures res >= 1
  end
end

# ============================================================================
# Formally Verified Chunk Partitioning Kernels
# ============================================================================

pub verified total def chunk_bounds(total: Int64, start: Int64, chunk_size: Int64) -> res: Int64
  requires total >= 0 && start >= 0 && start <= total && chunk_size > 0 && start <= Int64::MAX - chunk_size
  ensures  res >= start && res <= total && res - start <= chunk_size

  cand = start + chunk_size
  if cand > total
    total
  else
    cand
  end
end

pub verified total def clamp_threads(req: Int64) -> res: Int64
  ensures res >= 1 && res <= 64
  ensures (req < 1 ==> res == 1)
  ensures (req > 64 ==> res == 64)
  ensures (req >= 1 && req <= 64 ==> res == req)

  if req < 1
    1
  elsif req > 64
    64
  else
    req
  end
end

pub verified total def effective_chunks(total: Int64, max_threads: Int64, min_chunk: Int64) -> res: Int64
  requires total >= 0 && max_threads >= 1 && max_threads <= 64 && min_chunk >= 1
  ensures  res >= 1 && res <= max_threads
  ensures  (total < min_chunk ==> res == 1)

  by_size = total / min_chunk
  if by_size < 1
    1
  elsif by_size > max_threads
    max_threads
  else
    by_size
  end
end

# ============================================================================
# Parallelism Introspection & Range Partitioning
# ============================================================================

pub def num_threads -> Int64
  n = trusted(reason: "dm_rt_par_num_threads returns configured OS thread concurrency count") do
    dm_rt.dm_rt_par_num_threads
  end
  clamp_threads(n)
end

pub def chunk_range(total: Int64, num_chunks: Int64, idx: Int64) -> (Int64, Int64)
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

def sum_i64_slice(arr: Array[Int64], lo: Int64, hi: Int64) -> Int64
  acc = 0
  i = lo
  while i < hi
    acc += arr[i]
    i += 1
  end
  acc
end

def sum_f64_slice(arr: Array[Float64], lo: Int64, hi: Int64) -> Float64
  acc = 0.0
  i = lo
  while i < hi
    acc += arr[i]
    i += 1
  end
  acc
end

def dot_f64_slice(a: Array[Float64], b: Array[Float64], lo: Int64, hi: Int64) -> Float64
  acc = 0.0
  i = lo
  while i < hi
    acc += a[i] * b[i]
    i += 1
  end
  acc
end

def min_i64_slice(arr: Array[Int64], lo: Int64, hi: Int64) -> Int64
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

def max_i64_slice(arr: Array[Int64], lo: Int64, hi: Int64) -> Int64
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

def scale_f64_slice!(mut arr: Array[Float64], factor: Float64, lo: Int64, hi: Int64)
  i = lo
  while i < hi
    arr[i] = arr[i] * factor
    i += 1
  end
end

# ============================================================================
# Dynamic Recursive Divide-and-Conquer Workers (Respects `num_threads` 1..64)
# ============================================================================

const PAR_MIN_CHUNK: Int64 = 2048

def split_mid(lo: Int64, hi: Int64, left_threads: Int64, threads: Int64) -> Int64
  len = hi - lo
  q = len / threads
  r = len % threads
  lo + q * left_threads + (r * left_threads) / threads
end

def sum_i64_par(arr: Array[Int64], lo: Int64, hi: Int64, threads: Int64) -> Int64
  len = hi - lo
  if threads <= 1 || len < 2
    return sum_i64_slice(arr, lo, hi)
  end
  left_threads = threads / 2
  right_threads = threads - left_threads
  mid = split_mid(lo, hi, left_threads, threads)
  task_scope do |s|
    t = s.spawn { sum_i64_par(arr, lo, mid, left_threads) }
    r = sum_i64_par(arr, mid, hi, right_threads)
    t.join + r
  end
end

def sum_f64_par(arr: Array[Float64], lo: Int64, hi: Int64, threads: Int64) -> Float64
  len = hi - lo
  if threads <= 1 || len < 2
    return sum_f64_slice(arr, lo, hi)
  end
  left_threads = threads / 2
  right_threads = threads - left_threads
  mid = split_mid(lo, hi, left_threads, threads)
  task_scope do |s|
    t = s.spawn { sum_f64_par(arr, lo, mid, left_threads) }
    r = sum_f64_par(arr, mid, hi, right_threads)
    t.join + r
  end
end

def dot_f64_par(a: Array[Float64], b: Array[Float64], lo: Int64, hi: Int64, threads: Int64) -> Float64
  len = hi - lo
  if threads <= 1 || len < 2
    return dot_f64_slice(a, b, lo, hi)
  end
  left_threads = threads / 2
  right_threads = threads - left_threads
  mid = split_mid(lo, hi, left_threads, threads)
  task_scope do |s|
    t = s.spawn { dot_f64_par(a, b, lo, mid, left_threads) }
    r = dot_f64_par(a, b, mid, hi, right_threads)
    t.join + r
  end
end

def min_i64_par(arr: Array[Int64], lo: Int64, hi: Int64, threads: Int64) -> Int64
  len = hi - lo
  if threads <= 1 || len < 2
    return min_i64_slice(arr, lo, hi)
  end
  left_threads = threads / 2
  right_threads = threads - left_threads
  mid = split_mid(lo, hi, left_threads, threads)
  task_scope do |s|
    t = s.spawn { min_i64_par(arr, lo, mid, left_threads) }
    r = min_i64_par(arr, mid, hi, right_threads)
    l = t.join
    if l < r then l else r end
  end
end

def max_i64_par(arr: Array[Int64], lo: Int64, hi: Int64, threads: Int64) -> Int64
  len = hi - lo
  if threads <= 1 || len < 2
    return max_i64_slice(arr, lo, hi)
  end
  left_threads = threads / 2
  right_threads = threads - left_threads
  mid = split_mid(lo, hi, left_threads, threads)
  task_scope do |s|
    t = s.spawn { max_i64_par(arr, lo, mid, left_threads) }
    r = max_i64_par(arr, mid, hi, right_threads)
    l = t.join
    if l > r then l else r end
  end
end

def scale_f64_ptr_slice!(base: RawPtr, factor: Float64, lo: Int64, hi: Int64)
  trusted(reason: "disjoint [lo, hi) slice within caller-owned Array[Float64] backing buffer") do
    i = lo
    while i < hi
      p = Ffi.ptr_add(base, i * 8)
      Mem.write_f64(p, Mem.read_f64(p) * factor)
      i += 1
    end
  end
end

def scale_f64_ptr_par!(base: RawPtr, factor: Float64, lo: Int64, hi: Int64, threads: Int64)
  len = hi - lo
  if threads <= 1 || len < 2
    scale_f64_ptr_slice!(base, factor, lo, hi)
    return
  end
  left_threads = threads / 2
  right_threads = threads - left_threads
  mid = split_mid(lo, hi, left_threads, threads)
  task_scope do |s|
    t = s.spawn { scale_f64_ptr_par!(base, factor, lo, mid, left_threads); 0 }
    scale_f64_ptr_par!(base, factor, mid, hi, right_threads)
    _ = t.join
  end
end

# ============================================================================
# Public Parallel Array Reductions & Transforms (Dynamic `num_threads` Fan-Out)
# ============================================================================

pub def sum_i64_with_threads(arr: Array[Int64], req_threads: Int64) -> Int64
  n = arr.size.to_int
  return 0 if n == 0
  threads = effective_chunks(n, clamp_threads(req_threads), PAR_MIN_CHUNK)
  if threads < 2
    return sum_i64_slice(arr, 0, n)
  end
  sum_i64_par(arr, 0, n, threads)
end

pub def sum_i64(arr: Array[Int64]) -> Int64
  sum_i64_with_threads(arr, num_threads)
end

pub def sum_f64_with_threads(arr: Array[Float64], req_threads: Int64) -> Float64
  n = arr.size.to_int
  return 0.0 if n == 0
  threads = effective_chunks(n, clamp_threads(req_threads), PAR_MIN_CHUNK)
  if threads < 2
    return sum_f64_slice(arr, 0, n)
  end
  sum_f64_par(arr, 0, n, threads)
end

pub def sum_f64(arr: Array[Float64]) -> Float64
  sum_f64_with_threads(arr, num_threads)
end

pub def dot_f64_with_threads(a: Array[Float64], b: Array[Float64], req_threads: Int64) -> Float64
  na = a.size.to_int
  nb = b.size.to_int
  n = if na < nb then na else nb end
  return 0.0 if n == 0
  threads = effective_chunks(n, clamp_threads(req_threads), PAR_MIN_CHUNK)
  if threads < 2
    return dot_f64_slice(a, b, 0, n)
  end
  dot_f64_par(a, b, 0, n, threads)
end

pub def dot_f64(a: Array[Float64], b: Array[Float64]) -> Float64
  dot_f64_with_threads(a, b, num_threads)
end

pub def min_i64_with_threads(arr: Array[Int64], req_threads: Int64) -> Option[Int64]
  n = arr.size.to_int
  return None if n == 0
  threads = effective_chunks(n, clamp_threads(req_threads), PAR_MIN_CHUNK)
  if threads < 2
    return Some(min_i64_slice(arr, 0, n))
  end
  Some(min_i64_par(arr, 0, n, threads))
end

pub def min_i64(arr: Array[Int64]) -> Option[Int64]
  min_i64_with_threads(arr, num_threads)
end

pub def max_i64_with_threads(arr: Array[Int64], req_threads: Int64) -> Option[Int64]
  n = arr.size.to_int
  return None if n == 0
  threads = effective_chunks(n, clamp_threads(req_threads), PAR_MIN_CHUNK)
  if threads < 2
    return Some(max_i64_slice(arr, 0, n))
  end
  Some(max_i64_par(arr, 0, n, threads))
end

pub def max_i64(arr: Array[Int64]) -> Option[Int64]
  max_i64_with_threads(arr, num_threads)
end

pub def scale_f64_with_threads!(mut arr: Array[Float64], factor: Float64, req_threads: Int64)
  n = arr.size.to_int
  return if n == 0
  threads = effective_chunks(n, clamp_threads(req_threads), PAR_MIN_CHUNK)
  if threads < 2
    scale_f64_slice!(mut arr, factor, 0, n)
    return
  end
  base = arr.as_mut_ptr
  scale_f64_ptr_par!(base, factor, 0, n, threads)
end

pub def scale_f64!(mut arr: Array[Float64], factor: Float64)
  scale_f64_with_threads!(mut arr, factor, num_threads)
end

# Fallible map over `arr`, propagating the first `Err(e)` returned by `f`.
pub def try_map[T, U, E](arr: Array[T], f: Fn(T) -> Result[U, E]) -> Result[Array[U], E]
  n = arr.size.to_int
  out = Array[U].with_capacity(arr.size)
  i = 0
  while i < n
    res = f(arr[i])
    if res.err?
      return Err(res.unwrap_err)
    end
    out.push!(res.unwrap)
    i += 1
  end
  Ok(out)
end
