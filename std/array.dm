# Demantoid Standard Library — Array Helpers (Ruby-style Functional & Numeric Collections)

module StdArray

# === Preserved Core Helpers ===

pub def array_min_i64(items: Array[Int64]) -> Int64
  return 0 if items.empty?
  best = items.first
  items.each do |x|
    if x < best
      best = x
    end
  end
  best
end

pub def array_max_i64(items: Array[Int64]) -> Int64
  return 0 if items.empty?
  best = items.first
  items.each do |x|
    if x > best
      best = x
    end
  end
  best
end

pub def array_avg_f64(items: Array[Int64]) -> Float64
  return 0.0 if items.empty?
  total = items.sum
  total.to_f64 / items.size.to_f64
end

pub def join_i64(items: Array[Int64], sep: Str) -> String
  buf = StringBuf.with_capacity(items.size * 6 + 16)
  items.each_with_index do |val, idx|
    if idx > 0
      buf << sep
    end
    buf << "#{val}"
  end
  buf.freeze
end

# Exact 2-pass pre-sized join for zero reallocations
pub def join_strings(items: Array[String], sep: Str) -> String
  n = items.size.to_int
  return "" if n == 0
  total = 0
  i = 0
  while i < n
    total += items[i].size.to_int
    i += 1
  end
  if n > 1
    total += (n - 1) * sep.size.to_int
  end
  buf = StringBuf.with_capacity(total + 1)
  i = 0
  while i < n
    if i > 0
      buf << sep
    end
    buf << items[i]
    i += 1
  end
  buf.freeze
end

pub def range_array(lo: Int64, hi: Int64) -> Array[Int64]
  return Array[Int64].new if lo > hi
  out = Array[Int64].with_capacity(hi - lo + 1)
  i = lo
  while i <= hi
    out.push!(i)
    i += 1
  end
  out
end

# === Ruby Collection & Numeric Ergonomics ===

pub def array_min_i64_or(items: Array[Int64], fallback: Int64) -> Int64
  return fallback if items.empty?
  array_min_i64(items)
end

pub def array_max_i64_or(items: Array[Int64], fallback: Int64) -> Int64
  return fallback if items.empty?
  array_max_i64(items)
end

pub def array_min_f64(items: Array[Float64]) -> Float64
  n = items.size.to_int
  return 0.0 if n == 0
  best = items[0]
  i = 1
  while i < n
    v = items[i]
    if v < best
      best = v
    end
    i += 1
  end
  best
end

pub def array_max_f64(items: Array[Float64]) -> Float64
  n = items.size.to_int
  return 0.0 if n == 0
  best = items[0]
  i = 1
  while i < n
    v = items[i]
    if v > best
      best = v
    end
    i += 1
  end
  best
end

pub def array_sum_f64(items: Array[Float64]) -> Float64
  n = items.size.to_int
  acc = 0.0
  i = 0
  while i < n
    acc += items[i]
    i += 1
  end
  acc
end

pub def array_product_i64(items: Array[Int64]) -> Int64
  n = items.size.to_int
  acc = 1
  i = 0
  while i < n
    acc = acc * items[i]
    i += 1
  end
  acc
end

pub def array_index_i64(items: Array[Int64], target: Int64) -> Int64
  n = items.size.to_int
  i = 0
  while i < n
    return i if items[i] == target
    i += 1
  end
  -1
end

pub def array_index_str(items: Array[String], target: Str) -> Int64
  n = items.size.to_int
  i = 0
  while i < n
    return i if items[i] == target
    i += 1
  end
  -1
end

pub def array_include_i64?(items: Array[Int64], target: Int64) -> Bool
  array_index_i64(items, target) >= 0
end

pub def array_include_str?(items: Array[String], target: Str) -> Bool
  array_index_str(items, target) >= 0
end

pub def array_take_i64(items: Array[Int64], n: Int64) -> Array[Int64]
  return Array[Int64].new if n <= 0
  len = items.size.to_int
  limit = if n < len then n else len end
  out = Array[Int64].with_capacity(limit)
  i = 0
  while i < limit
    out.push!(items[i])
    i += 1
  end
  out
end

pub def array_drop_i64(items: Array[Int64], n: Int64) -> Array[Int64]
  len = items.size.to_int
  start = if n < 0 then 0 else n end
  return Array[Int64].new if start >= len
  out = Array[Int64].with_capacity(len - start)
  i = start
  while i < len
    out.push!(items[i])
    i += 1
  end
  out
end

pub def array_slice_i64(items: Array[Int64], start: Int64, count: Int64) -> Array[Int64]
  len = items.size.to_int
  return Array[Int64].new if count <= 0 || start >= len
  s = if start < 0 then 0 else start end
  avail = len - s
  take_n = if count < avail then count else avail end
  out = Array[Int64].with_capacity(take_n)
  i = 0
  while i < take_n
    out.push!(items[s + i])
    i += 1
  end
  out
end

pub def array_uniq_i64(items: Array[Int64]) -> Array[Int64]
  n = items.size.to_int
  out = Array[Int64].with_capacity(n)
  i = 0
  while i < n
    v = items[i]
    if !array_include_i64?(out, v)
      out.push!(v)
    end
    i += 1
  end
  out
end

pub def array_uniq_str(items: Array[String]) -> Array[String]
  n = items.size.to_int
  out = Array[String].with_capacity(n)
  i = 0
  while i < n
    v = items[i]
    if !array_include_str?(out, v)
      out.push!(v.to_string)
    end
    i += 1
  end
  out
end

pub def array_concat_i64(a: Array[Int64], b: Array[Int64]) -> Array[Int64]
  na = a.size.to_int
  nb = b.size.to_int
  out = Array[Int64].with_capacity(na + nb)
  i = 0
  while i < na
    out.push!(a[i])
    i += 1
  end
  i = 0
  while i < nb
    out.push!(b[i])
    i += 1
  end
  out
end

pub def array_reverse_copy_i64(items: Array[Int64]) -> Array[Int64]
  n = items.size.to_int
  out = Array[Int64].with_capacity(n)
  i = n - 1
  while i >= 0
    out.push!(items[i])
    i -= 1
  end
  out
end

pub def array_fill_f64(n: Int64, val: Float64) -> Array[Float64]
  return Array[Float64].new if n <= 0
  out = Array[Float64].with_capacity(n)
  i = 0
  while i < n
    out.push!(val)
    i += 1
  end
  out
end

pub def array_linspace(lo: Float64, hi: Float64, n: Int64) -> Array[Float64]
  return Array[Float64].new if n <= 0
  out = Array[Float64].with_capacity(n)
  if n == 1
    out.push!(lo)
    return out
  end
  step = (hi - lo) / (n - 1).to_f64
  i = 0
  while i < n
    if i == n - 1
      out.push!(hi)
    else
      out.push!(lo + i.to_f64 * step)
    end
    i += 1
  end
  out
end

pub def join_f64(items: Array[Float64], sep: Str, prec: Int64) -> String
  n = items.size.to_int
  return "" if n == 0
  buf = StringBuf.with_capacity(n * 12 + 16)
  i = 0
  while i < n
    if i > 0
      buf << sep
    end
    buf << Math.fmt_f64(items[i], prec)
    i += 1
  end
  buf.freeze
end
