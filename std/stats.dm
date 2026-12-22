# Demantoid Standard Library — Statistics (Welford Streaming, Quantiles, OLS & Time Series)

module StdStats
import std.math
import std.algo

# === Verified Kernels (Lean 4 Proved) ===

pub verified total def stat_histogram_bucket(scaled_pos: Int64, span: Int64, num_buckets: Int64) -> res: Int64
  requires scaled_pos >= 0 && span > 0 && num_buckets > 0 && scaled_pos <= 1000000000 && num_buckets <= 10000
  ensures  res >= 0 && res < num_buckets

  raw = (scaled_pos * num_buckets) / span
  if raw < 0
    0
  else
    if raw >= num_buckets then num_buckets - 1 else raw end
  end
end

pub verified total def stat_moving_avg_len(n: Int64, window: Int64) -> res: Int64
  requires n >= 0 && window > 0
  ensures  res >= 0 && res <= n && (n >= window ==> res == n - window + 1)

  if n < window then 0 else n - window + 1 end
end

pub verified total def stat_percentile_rank(p: Int64, n: Int64) -> res: Int64
  requires p >= 0 && p <= 100 && n > 0 && n <= 1000000000
  ensures  res >= 0 && res < n

  raw = (p * (n - 1)) / 100
  if raw < 0
    0
  else
    if raw >= n then n - 1 else raw end
  end
end

# === Single-Pass Welford Streaming Statistics ===

pub struct WelfordStats
  count: Int64
  mean: Float64
  m2: Float64
end

impl WelfordStats
  pub def new -> WelfordStats
    WelfordStats.new(count: 0, mean: 0.0, m2: 0.0)
  end

  pub def push!(x: Float64)
    @count += 1
    delta = x - @mean
    @mean += delta / @count.to_f64
    delta2 = x - @mean
    @m2 += delta * delta2
  end

  pub def variance -> Float64
    return 0.0 if @count == 0
    @m2 / @count.to_f64
  end

  pub def sample_variance -> Float64
    return 0.0 if @count < 2
    @m2 / (@count - 1).to_f64
  end

  pub def stddev -> Float64
    return 0.0 if @count == 0
    Math.sqrt(@m2 / @count.to_f64)
  end

  pub def sample_stddev -> Float64
    return 0.0 if @count < 2
    Math.sqrt(@m2 / (@count - 1).to_f64)
  end
end

# === Summary & Regression Structs ===

pub struct Summary5
  count: Int64
  min: Float64
  q1: Float64
  median: Float64
  q3: Float64
  max: Float64
  mean: Float64
  stddev: Float64
end

pub struct LinearFit
  slope: Float64
  intercept: Float64
  r2: Float64
end

# === Private Helpers ===

def stat_copy_sorted_f64(xs: Array[Float64]) -> Array[Float64]
  n = xs.size.to_int
  out = Array[Float64].with_capacity(n)
  i = 0
  while i < n
    out.push!(xs[i])
    i += 1
  end
  sort_f64!(mut out)
  out
end

def stat_sorted_quantile(sorted: Array[Float64], q: Float64) -> Float64
  n = sorted.size.to_int
  return 0.0 if n == 0
  return sorted[0] if n == 1
  qc = clamp_f64(q, 0.0, 1.0)
  pos = qc * (n - 1).to_f64
  lo = Math.floor(pos).to_i64
  hi = Math.ceil(pos).to_i64
  if lo < 0
    lo = 0
  end
  if hi >= n
    hi = n - 1
  end
  return sorted[lo] if lo == hi
  frac = pos - lo.to_f64
  sorted[lo] + frac * (sorted[hi] - sorted[lo])
end

# === Descriptive Statistics ===

pub def stat_mean(xs: Array[Float64]) -> Float64
  n = xs.size.to_int
  return 0.0 if n == 0
  acc = 0.0
  i = 0
  while i < n
    acc += xs[i]
    i += 1
  end
  acc / n.to_f64
end

pub def stat_variance(xs: Array[Float64]) -> Float64
  n = xs.size.to_int
  return 0.0 if n == 0
  w = WelfordStats.new
  i = 0
  while i < n
    w.push!(xs[i])
    i += 1
  end
  w.variance
end

pub def stat_sample_variance(xs: Array[Float64]) -> Float64
  n = xs.size.to_int
  return 0.0 if n < 2
  w = WelfordStats.new
  i = 0
  while i < n
    w.push!(xs[i])
    i += 1
  end
  w.sample_variance
end

pub def stat_stddev(xs: Array[Float64]) -> Float64
  Math.sqrt(stat_variance(xs))
end

pub def stat_sample_stddev(xs: Array[Float64]) -> Float64
  Math.sqrt(stat_sample_variance(xs))
end

pub def stat_quantile(xs: Array[Float64], q: Float64) -> Float64
  return 0.0 if xs.empty?
  sorted = stat_copy_sorted_f64(xs)
  stat_sorted_quantile(sorted, q)
end

pub def stat_median(xs: Array[Float64]) -> Float64
  stat_quantile(xs, 0.5)
end

pub def stat_iqr(xs: Array[Float64]) -> Float64
  return 0.0 if xs.empty?
  sorted = stat_copy_sorted_f64(xs)
  stat_sorted_quantile(sorted, 0.75) - stat_sorted_quantile(sorted, 0.25)
end

pub def stat_summary(xs: Array[Float64]) -> Summary5
  n = xs.size.to_int
  if n == 0
    return Summary5.new(
      count: 0,
      min: 0.0,
      q1: 0.0,
      median: 0.0,
      q3: 0.0,
      max: 0.0,
      mean: 0.0,
      stddev: 0.0
    )
  end

  w = WelfordStats.new
  sorted = Array[Float64].with_capacity(n)
  i = 0
  while i < n
    v = xs[i]
    w.push!(v)
    sorted.push!(v)
    i += 1
  end
  sort_f64!(mut sorted)

  Summary5.new(
    count: n,
    min: sorted[0],
    q1: stat_sorted_quantile(sorted, 0.25),
    median: stat_sorted_quantile(sorted, 0.5),
    q3: stat_sorted_quantile(sorted, 0.75),
    max: sorted[n - 1],
    mean: w.mean,
    stddev: w.stddev
  )
end

# === Covariance, Correlation & Ordinary Least Squares Regression ===

pub def stat_covariance(xs: Array[Float64], ys: Array[Float64]) -> Float64
  nx = xs.size.to_int
  ny = ys.size.to_int
  n = if nx < ny then nx else ny end
  return 0.0 if n < 2

  mx = 0.0
  my = 0.0
  i = 0
  while i < n
    mx += xs[i]
    my += ys[i]
    i += 1
  end
  mx = mx / n.to_f64
  my = my / n.to_f64

  sxy = 0.0
  i = 0
  while i < n
    sxy += (xs[i] - mx) * (ys[i] - my)
    i += 1
  end
  sxy / (n - 1).to_f64
end

pub def stat_pearson_corr(xs: Array[Float64], ys: Array[Float64]) -> Float64
  nx = xs.size.to_int
  ny = ys.size.to_int
  n = if nx < ny then nx else ny end
  return 0.0 if n < 2

  mx = 0.0
  my = 0.0
  i = 0
  while i < n
    mx += xs[i]
    my += ys[i]
    i += 1
  end
  mx = mx / n.to_f64
  my = my / n.to_f64

  sxx = 0.0
  syy = 0.0
  sxy = 0.0
  i = 0
  while i < n
    dx = xs[i] - mx
    dy = ys[i] - my
    sxx += dx * dx
    syy += dy * dy
    sxy += dx * dy
    i += 1
  end
  denom = Math.sqrt(sxx * syy)
  return 0.0 if denom == 0.0
  sxy / denom
end

pub def stat_linear_regression(xs: Array[Float64], ys: Array[Float64]) -> LinearFit
  nx = xs.size.to_int
  ny = ys.size.to_int
  n = if nx < ny then nx else ny end
  if n < 2
    return LinearFit.new(slope: 0.0, intercept: 0.0, r2: 0.0)
  end

  mx = 0.0
  my = 0.0
  i = 0
  while i < n
    mx += xs[i]
    my += ys[i]
    i += 1
  end
  mx = mx / n.to_f64
  my = my / n.to_f64

  sxx = 0.0
  syy = 0.0
  sxy = 0.0
  i = 0
  while i < n
    dx = xs[i] - mx
    dy = ys[i] - my
    sxx += dx * dx
    syy += dy * dy
    sxy += dx * dy
    i += 1
  end

  if sxx == 0.0
    return LinearFit.new(slope: 0.0, intercept: my, r2: 0.0)
  end

  slope = sxy / sxx
  intercept = my - slope * mx
  r2 = if syy == 0.0 then 1.0 else clamp_f64((sxy * sxy) / (sxx * syy), 0.0, 1.0) end
  LinearFit.new(slope: slope, intercept: intercept, r2: r2)
end

# === Feature Engineering & Time Series ===

pub def stat_z_scores(xs: Array[Float64]) -> Array[Float64]
  n = xs.size.to_int
  out = Array[Float64].with_capacity(n)
  return out if n == 0

  w = WelfordStats.new
  i = 0
  while i < n
    w.push!(xs[i])
    i += 1
  end
  mu = w.mean
  sd = w.stddev
  i = 0
  while i < n
    if sd == 0.0
      out.push!(0.0)
    else
      out.push!((xs[i] - mu) / sd)
    end
    i += 1
  end
  out
end

pub def stat_min_max_scale(xs: Array[Float64]) -> Array[Float64]
  n = xs.size.to_int
  out = Array[Float64].with_capacity(n)
  return out if n == 0

  lo = xs[0]
  hi = xs[0]
  i = 1
  while i < n
    v = xs[i]
    if v < lo
      lo = v
    end
    if v > hi
      hi = v
    end
    i += 1
  end
  span = hi - lo
  i = 0
  while i < n
    if span == 0.0
      out.push!(0.0)
    else
      out.push!((xs[i] - lo) / span)
    end
    i += 1
  end
  out
end

# O(N) sliding-window simple moving average
pub def stat_moving_avg(xs: Array[Float64], window: Int64) -> Array[Float64]
  n = xs.size.to_int
  return Array[Float64].new if window <= 0 || n < window
  out_len = stat_moving_avg_len(n, window)
  out = Array[Float64].with_capacity(out_len)

  wsum = 0.0
  i = 0
  while i < window
    wsum += xs[i]
    i += 1
  end
  wf = window.to_f64
  out.push!(wsum / wf)

  i = window
  while i < n
    wsum += xs[i] - xs[i - window]
    out.push!(wsum / wf)
    i += 1
  end
  out
end

# Exponential Moving Average (EMA)
pub def stat_ema(xs: Array[Float64], alpha: Float64) -> Array[Float64]
  n = xs.size.to_int
  out = Array[Float64].with_capacity(n)
  return out if n == 0

  a = clamp_f64(alpha, 0.0, 1.0)
  one_minus = 1.0 - a
  ema = xs[0]
  out.push!(ema)
  i = 1
  while i < n
    ema = a * xs[i] + one_minus * ema
    out.push!(ema)
    i += 1
  end
  out
end

# Fixed-bucket histogram over [min(xs), max(xs)]
pub def stat_histogram(xs: Array[Float64], num_buckets: Int64) -> Array[Int64]
  return Array[Int64].new if num_buckets <= 0
  bins = Array[Int64].with_capacity(num_buckets)
  i = 0
  while i < num_buckets
    bins.push!(0)
    i += 1
  end
  n = xs.size.to_int
  return bins if n == 0

  lo = xs[0]
  hi = xs[0]
  i = 1
  while i < n
    v = xs[i]
    if v < lo
      lo = v
    end
    if v > hi
      hi = v
    end
    i += 1
  end

  span = hi - lo
  if span == 0.0
    bins[0] = n
    return bins
  end

  scale = 1000000
  i = 0
  while i < n
    norm = (xs[i] - lo) / span
    scaled = Math.floor(norm * scale.to_f64).to_i64
    if scaled < 0
      scaled = 0
    end
    if scaled > scale
      scaled = scale
    end
    b = stat_histogram_bucket(scaled, scale, num_buckets)
    bins[b] = bins[b] + 1
    i += 1
  end
  bins
end
