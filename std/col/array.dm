# Demantoid Standard Library — Generic Array Utilities

module StdColArray

import std.prelude
import std.col.set

# ============================================================
# Verified Chunk, Window & Slice Bound Kernels (Formally Verified)
# ============================================================

pub verified total def chunk_count(n: Int64, chunk_size: Int64) -> res: Int64
  requires n >= 0 && chunk_size > 0 && n <= 1000000000 && chunk_size <= 1000000000
  ensures  res >= 0
  ensures  n == 0 ==> res == 0
  ensures  n > 0 ==> res == (n + chunk_size - 1) / chunk_size

  if n == 0
    0
  else
    (n + chunk_size - 1) / chunk_size
  end
end

pub verified total def window_count(n: Int64, win_size: Int64) -> res: Int64
  requires n >= 0 && win_size > 0 && n <= 1000000000 && win_size <= 1000000000
  ensures  res >= 0
  ensures  win_size > n ==> res == 0
  ensures  win_size <= n ==> res == n - win_size + 1

  if win_size > n
    0
  else
    n - win_size + 1
  end
end

# ============================================================
# Accessors & Extrema
# ============================================================

pub def first[T](arr: Array[T]) -> Option[T]
  return None if arr.empty?
  Some(arr[0])
end

pub def last[T](arr: Array[T]) -> Option[T]
  n = arr.size.to_int
  return None if n == 0
  Some(arr[n - 1])
end

pub def min[T: Comparable](arr: Array[T]) -> Option[T]
  n = arr.size.to_int
  return None if n == 0
  best = arr[0]
  i = 1
  while i < n
    if arr[i].compare(best) < 0
      best = arr[i]
    end
    i += 1
  end
  Some(best)
end

pub def max[T: Comparable](arr: Array[T]) -> Option[T]
  n = arr.size.to_int
  return None if n == 0
  best = arr[0]
  i = 1
  while i < n
    if arr[i].compare(best) > 0
      best = arr[i]
    end
    i += 1
  end
  Some(best)
end

# ============================================================
# Search & Predicates
# ============================================================

pub def contains?[T: Equatable](arr: Array[T], target: T) -> Bool
  n = arr.size.to_int
  i = 0
  while i < n
    return true if arr[i].equals?(target)
    i += 1
  end
  false
end

pub def index_of[T: Equatable](arr: Array[T], target: T) -> Option[Int64]
  n = arr.size.to_int
  i = 0
  while i < n
    return Some(i) if arr[i].equals?(target)
    i += 1
  end
  None
end

# ============================================================
# Slicing, Combining & Deduplication
# ============================================================

pub def take[T](arr: Array[T], n: Int64) -> Array[T]
  len = arr.size.to_int
  lim = if n <= 0 then 0 elsif n > len then len else n end
  out = Array[T].with_capacity(lim.to_u64)
  i = 0
  while i < lim
    out.push!(arr[i])
    i += 1
  end
  out
end

pub def drop[T](arr: Array[T], n: Int64) -> Array[T]
  len = arr.size.to_int
  start = if n <= 0 then 0 elsif n > len then len else n end
  rem = len - start
  out = Array[T].with_capacity(rem.to_u64)
  i = start
  while i < len
    out.push!(arr[i])
    i += 1
  end
  out
end

pub def slice[T](arr: Array[T], start: Int64, stop: Int64) -> Array[T]
  len = arr.size.to_int
  lo = if start < 0 then 0 elsif start > len then len else start end
  hi = if stop < lo then lo elsif stop > len then len else stop end
  out = Array[T].with_capacity((hi - lo).to_u64)
  i = lo
  while i < hi
    out.push!(arr[i])
    i += 1
  end
  out
end

pub def concat[T](a: Array[T], b: Array[T]) -> Array[T]
  na = a.size.to_int
  nb = b.size.to_int
  out = Array[T].with_capacity((na + nb).to_u64)
  i = 0
  while i < na
    out.push!(a[i])
    i += 1
  end
  j = 0
  while j < nb
    out.push!(b[j])
    j += 1
  end
  out
end

pub def uniq[T: Hashable + Equatable](arr: Array[T]) -> Array[T]
  n = arr.size.to_int
  out = Array[T].with_capacity(n.to_u64)
  return out if n == 0
  seen = Set[T].with_capacity(n)
  i = 0
  while i < n
    v = arr[i]
    if seen.add!(v)
      out.push!(v)
    end
    i += 1
  end
  out
end

pub def zip[A, B](a: Array[A], b: Array[B]) -> Array[(A, B)]
  na = a.size.to_int
  nb = b.size.to_int
  lim = if na < nb then na else nb end
  out = Array[(A, B)].with_capacity(lim.to_u64)
  i = 0
  while i < lim
    out.push!((a[i], b[i]))
    i += 1
  end
  out
end

pub def fill[T](val: T, n: Int64) -> Array[T]
  cnt = if n < 0 then 0 else n end
  out = Array[T].with_capacity(cnt.to_u64)
  i = 0
  while i < cnt
    out.push!(val)
    i += 1
  end
  out
end

pub def chunks[T](arr: Array[T], size: Int64) -> Array[Array[T]]
  out = Array[Array[T]].new
  return out if size <= 0
  n = arr.size.to_int
  i = 0
  while i < n
    stop = if i + size < n then i + size else n end
    chunk = Array[T].with_capacity((stop - i).to_u64)
    j = i
    while j < stop
      chunk.push!(arr[j])
      j += 1
    end
    out.push!(take chunk)
    i = stop
  end
  out
end

pub def windows[T](arr: Array[T], size: Int64) -> Array[Array[T]]
  out = Array[Array[T]].new
  n = arr.size.to_int
  return out if size <= 0 || size > n
  lim = n - size + 1
  i = 0
  while i < lim
    win = Array[T].with_capacity(size.to_u64)
    j = 0
    while j < size
      win.push!(arr[i + j])
      j += 1
    end
    out.push!(take win)
    i += 1
  end
  out
end

pub def flatten[T](arrs: Array[Array[T]]) -> Array[T]
  outer_n = arrs.size.to_int
  total = 0
  i = 0
  while i < outer_n
    total += arrs[i].size.to_int
    i += 1
  end
  out = Array[T].with_capacity(total.to_u64)
  i = 0
  while i < outer_n
    sub = arrs[i]
    m = sub.size.to_int
    j = 0
    while j < m
      out.push!(sub[j])
      j += 1
    end
    i += 1
  end
  out
end

pub def join[T: Printable](arr: Array[T], sep: StrView) -> String
  n = arr.size.to_int
  return "" if n == 0
  mut buf = String.with_capacity(n * 8 + 16)
  i = 0
  while i < n
    if i > 0
      buf << sep
    end
    buf << arr[i].to_s
    i += 1
  end
  buf
end

# ============================================================
# Numeric Reducers & Generators
# ============================================================

pub def sum_i64(arr: Array[Int64]) -> Int64
  total = 0
  n = arr.size.to_int
  i = 0
  while i < n
    total += arr[i]
    i += 1
  end
  total
end

pub def sum_f64(arr: Array[Float64]) -> Float64
  total = 0.0
  n = arr.size.to_int
  i = 0
  while i < n
    total += arr[i]
    i += 1
  end
  total
end

pub def product_i64(arr: Array[Int64]) -> Int64
  prod = 1
  n = arr.size.to_int
  i = 0
  while i < n
    prod *= arr[i]
    i += 1
  end
  prod
end

pub def linspace(start: Float64, stop: Float64, count: Int64) -> Array[Float64]
  return Array[Float64].new if count <= 0
  out = Array[Float64].with_capacity(count.to_u64)
  if count == 1
    out.push!(start)
    return out
  end
  step = (stop - start) / (count - 1).to_f64
  i = 0
  while i < count
    if i == count - 1
      out.push!(stop)
    else
      out.push!(start + i.to_f64 * step)
    end
    i += 1
  end
  out
end
