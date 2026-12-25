# Program 15: Data Science, Math, Stats, Linear Algebra, Generic Algorithms & RFC 4180 CSV Suite
# Tests ALL 6 data-science & algorithm modules end-to-end:
#   std.math, std.col.array, std.data.csv, std.col.algo, std.math.stats, std.math.linalg

module StdDatasciAlgoSuite
import std.prelude
import std.math
import std.col.array
import std.data.csv
import std.col.algo
import std.math.stats
import std.math.linalg

def test_math
  puts "[1/6] Testing std.math ..."

  # Verified integer kernels
  assert math.abs_i64(-99) == 99
  assert math.min_i64(12, -5) == -5
  assert math.max_i64(12, -5) == 12
  assert math.clamp_i64(150, 0, 100) == 100
  assert math.safe_div(43, 5) == 8
  assert math.sign_i64(-7) == -1
  assert math.sign_i64(0) == 0
  assert math.sign_i64(42) == 1

  assert math.div_ceil(0, 5) == 0
  assert math.div_ceil(10, 3) == 4
  assert math.div_ceil(9, 3) == 3
  assert math.mod_euclid(-1, 5) == 4
  assert math.mod_euclid(-7, 5) == 3
  assert math.mod_euclid(7, 5) == 2
  assert math.midpoint(10, 20) == 15
  assert math.midpoint(-10, 10) == 0

  assert math.saturating_add(Int64::MAX - 5, 100) == Int64::MAX
  assert math.saturating_add(Int64::MIN + 5, -100) == Int64::MIN
  assert math.saturating_add(40, 2) == 42
  assert math.saturating_sub(Int64::MIN + 3, 50) == Int64::MIN
  assert math.saturating_sub(Int64::MAX - 3, -50) == Int64::MAX
  assert math.saturating_sub(100, 58) == 42

  assert math.sum_range(1, 100) == 5050
  assert math.sum_range(10, 5) == 0
  assert math.sum_range(1, 1000) == 500500
  assert math.sum_range(-5, 5) == 0
  assert math.sum_range(-10, -1) == -55

  # Number theory
  assert math.gcd(48, 18) == 6
  assert math.lcm(12, 18) == 36
  assert math.pow_i64(2, 10) == 1024
  assert math.isqrt(200) == 14
  assert math.factorial(0) == 1
  assert math.factorial(1) == 1
  assert math.factorial(6) == 720
  assert math.factorial(12) == 479001600
  assert math.binomial(10, 3) == 120
  assert math.binomial(20, 10) == 184756
  assert math.binomial(5, 6) == 0

  assert !math.is_prime?(0)
  assert !math.is_prime?(1)
  assert math.is_prime?(2)
  assert math.is_prime?(3)
  assert !math.is_prime?(4)
  assert math.is_prime?(97)
  assert !math.is_prime?(91)
  assert math.is_prime?(7919)

  # Float64 math suite
  assert math.approx_eq?(math.TAU, 2.0 * math.PI, 0.0000001)
  assert math.approx_eq?(math.sqrt(2.0), 1.41421356, 0.000001)
  assert math.approx_eq?(math.cbrt(27.0), 3.0, 0.000001)
  assert math.approx_eq?(math.sin(math.PI / 2.0), 1.0, 0.000001)
  assert math.approx_eq?(math.cos(math.PI), -1.0, 0.000001)
  assert math.approx_eq?(math.tan(math.PI / 4.0), 1.0, 0.000001)
  assert math.approx_eq?(math.atan2(1.0, 1.0), math.PI / 4.0, 0.000001)
  assert math.approx_eq?(math.ln(math.exp(2.5)), 2.5, 0.000001)
  assert math.approx_eq?(math.ln(math.E), 1.0, 0.000001)
  assert math.approx_eq?(math.log2(1024.0), 10.0, 0.000001)
  assert math.approx_eq?(math.log10(1000.0), 3.0, 0.000001)
  assert math.approx_eq?(math.pow(2.0, 8.0), 256.0, 0.000001)
  assert math.approx_eq?(math.fmod(7.5, 2.0), 1.5, 0.000001)
  assert math.floor(3.9) == 3.0
  assert math.ceil(3.1) == 4.0
  assert math.round(3.6) == 4.0
  assert math.abs_f64(-4.25) == 4.25
  assert math.min_f64(1.5, -2.5) == -2.5
  assert math.max_f64(1.5, -2.5) == 1.5
  assert math.clamp_f64(12.0, 0.0, 10.0) == 10.0
  assert math.approx_eq?(math.lerp(10.0, 20.0, 0.25), 12.5, 0.000001)
  assert math.approx_eq?(math.rad_to_deg(math.deg_to_rad(180.0)), 180.0, 0.000001)
  assert math.finite?(42.0)
  assert !math.nan?(42.0)
  assert math.fmt_f64(3.14159, 2) == "3.14"

  puts "      std.math PASS"
end

def test_array
  puts "[2/6] Testing std.col.array ..."

  empty_i = Array[Int64].new
  assert array.min(empty_i).none?
  assert array.max(empty_i).none?

  xs = [5, 2, 9, 2, 7, 5, 1]
  assert array.min(xs).unwrap_or(-1) == 1
  assert array.max(xs).unwrap_or(-1) == 9
  assert array.product_i64([2, 3, 4, 5]) == 120
  assert array.contains?(xs, 9)
  assert !array.contains?(xs, 42)
  assert array.index_of(xs, 9).unwrap_or(-1) == 2
  assert array.index_of(xs, 99).none?

  taken = array.take(xs, 3)
  assert array.join(taken, ",") == "5,2,9"
  dropped = array.drop(xs, 4)
  assert array.join(dropped, ",") == "7,5,1"
  sliced = array.slice(xs, 2, 5)
  assert array.join(sliced, ",") == "9,2,7"
  u = array.uniq(xs)
  assert array.join(u, ",") == "5,2,9,7,1"
  cat = array.concat([1, 2], [3, 4])
  assert array.join(cat, "-") == "1-2-3-4"

  rev = [10, 20, 30]
  algo.reverse!(mut rev)
  assert array.join(rev, ",") == "30,20,10"

  strs = Array[String].new
  strs.push!("ruby")
  strs.push!("rust")
  strs.push!("ruby")
  strs.push!("lean")
  assert array.contains?(strs, "lean")
  assert array.index_of(strs, "rust").unwrap_or(-1) == 1
  assert array.index_of(strs, "go").none?
  us = array.uniq(strs)
  assert array.join(us, " | ") == "ruby | rust | lean"

  fs = array.fill(2.5, 4)
  assert math.approx_eq?(array.sum_f64(fs), 10.0, 0.000001)
  ls = array.linspace(0.0, 1.0, 5)
  assert ls.size.to_int == 5
  assert math.approx_eq?(array.min(ls).unwrap_or(-1.0), 0.0, 0.000001)
  assert math.approx_eq?(array.max(ls).unwrap_or(-1.0), 1.0, 0.000001)
  assert math.approx_eq?(ls[2], 0.5, 0.000001)

  puts "      std.col.array PASS"
end

def test_csv_and_stats
  puts "[3/6] Testing std.data.csv + std.math.stats pipeline ..."

  # Multiline RFC 4180 CSV with quoted embedded newlines, commas & escaped quotes
  csv_doc = "id,label,x,y,note\n1,\"alpha, 1\",1.0,3.5,\"Line 1\nLine 2\"\n2,beta,2.0,6.0,\"Quoted \"\"ok\"\"\"\n3,gamma,3.0,8.5,plain\n4,delta,4.0,11.0,plain\n5,epsilon,5.0,13.5,last\n"

  rows = csv.parse_rows(csv_doc) or return 1
  assert rows.size.to_int == 6
  assert csv.row_count(csv_doc) == 6

  hdrs = csv.headers(csv_doc)
  assert hdrs.size.to_int == 5
  assert hdrs[0] == "id"
  assert hdrs[2] == "x"
  assert hdrs[4] == "note"

  # Lookups
  assert csv.cell(csv_doc, 1, 1).unwrap_or("") == "alpha, 1"
  assert csv.cell(csv_doc, 1, 4).unwrap_or("") == "Line 1\nLine 2"
  assert csv.get_by_header(csv_doc, 0, "note").unwrap_or("") == "Line 1\nLine 2"
  assert csv.get_by_header(csv_doc, 1, "note").unwrap_or("") == "Quoted \"ok\""
  assert csv.get_by_header(csv_doc, 4, "label").unwrap_or("") == "epsilon"

  # Typed column extraction
  ids = csv.column_i64(csv_doc, "id")
  assert ids.size.to_int == 5
  assert ids[0] == 1 && ids[4] == 5
  labels = csv.column_str(csv_doc, "label")
  assert labels[0] == "alpha, 1" && labels[3] == "delta"
  xs = csv.column_f64(csv_doc, "x")
  ys = csv.column_f64(csv_doc, "y")
  assert xs.size.to_int == 5 && ys.size.to_int == 5

  # CsvBuilder & join_row_with round-trip
  cb = CsvBuilder.new
  r0 = Array[String].new
  r0.push!("name")
  r0.push!("bio")
  cb.row!(r0)
  r1 = Array[String].new
  r1.push!("Ada, Lovelace")
  r1.push!("First \"programmer\"\n1843")
  cb.row!(r1)
  built = cb.build!
  assert csv.row_count(built) == 2
  assert csv.get_by_header(built, 0, "name").unwrap_or("") == "Ada, Lovelace"
  assert csv.get_by_header(built, 0, "bio").unwrap_or("") == "First \"programmer\"\n1843"
  assert csv.join_row_with(r0, ";") == "name;bio"
  assert csv.quote("plain") == "plain"
  assert csv.quote("a,b") == "\"a,b\""

  # Feed CSV Float64 columns directly into std.math.stats!
  w = WelfordStats.empty
  i = 0
  while i < ys.size.to_int
    w.push!(ys[i])
    i += 1
  end
  assert w.count == 5
  assert math.approx_eq?(w.mean, 8.5, 0.000001)
  assert math.approx_eq?(w.variance, 12.5, 0.000001)
  assert math.approx_eq?(w.sample_variance, 15.625, 0.000001)
  assert math.approx_eq?(w.stddev, math.sqrt(12.5), 0.000001)
  assert math.approx_eq?(w.sample_stddev, math.sqrt(15.625), 0.000001)

  assert math.approx_eq?(stats.mean(xs), 3.0, 0.000001)
  assert math.approx_eq?(stats.median(xs), 3.0, 0.000001)
  assert math.approx_eq?(stats.variance(xs), 2.0, 0.000001)
  assert math.approx_eq?(stats.sample_variance(xs), 2.5, 0.000001)
  assert math.approx_eq?(stats.stddev(xs), math.sqrt(2.0), 0.000001)
  assert math.approx_eq?(stats.sample_stddev(xs), math.sqrt(2.5), 0.000001)
  assert math.approx_eq?(stats.quantile(xs, 0.25), 2.0, 0.000001)
  assert math.approx_eq?(stats.quantile(xs, 0.75), 4.0, 0.000001)
  assert math.approx_eq?(stats.iqr(xs), 2.0, 0.000001)

  s5 = stats.summary(ys)
  assert s5.count == 5
  assert math.approx_eq?(s5.min, 3.5, 0.000001)
  assert math.approx_eq?(s5.median, 8.5, 0.000001)
  assert math.approx_eq?(s5.max, 13.5, 0.000001)
  assert math.approx_eq?(s5.mean, 8.5, 0.000001)

  # Exact OLS linear regression: y = 2.5 * x + 1.0
  assert math.approx_eq?(stats.covariance(xs, ys), 6.25, 0.000001)
  assert math.approx_eq?(stats.pearson_corr(xs, ys), 1.0, 0.000001)
  fit = stats.linear_regression(xs, ys)
  assert math.approx_eq?(fit.slope, 2.5, 0.000001)
  assert math.approx_eq?(fit.intercept, 1.0, 0.000001)
  assert math.approx_eq?(fit.r2, 1.0, 0.000001)

  # Feature engineering & time series
  zs = stats.z_scores(xs)
  assert math.approx_eq?(stats.mean(zs), 0.0, 0.000001)
  assert math.approx_eq?(stats.stddev(zs), 1.0, 0.000001)

  mm = stats.min_max_scale(xs)
  assert math.approx_eq?(mm[0], 0.0, 0.000001)
  assert math.approx_eq?(mm[2], 0.5, 0.000001)
  assert math.approx_eq?(mm[4], 1.0, 0.000001)

  ma = stats.moving_avg(xs, 3)
  assert ma.size.to_int == stats.moving_avg_len(5, 3)
  assert math.approx_eq?(ma[0], 2.0, 0.000001)
  assert math.approx_eq?(ma[1], 3.0, 0.000001)
  assert math.approx_eq?(ma[2], 4.0, 0.000001)

  ema = stats.ema([10.0, 20.0, 30.0], 0.5)
  assert math.approx_eq?(ema[0], 10.0, 0.000001)
  assert math.approx_eq?(ema[1], 15.0, 0.000001)
  assert math.approx_eq?(ema[2], 22.5, 0.000001)

  hist = stats.histogram([0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0], 5)
  assert hist.size.to_int == 5
  assert hist.sum == 11
  assert stats.histogram_bucket(500, 1000, 10) == 5
  assert stats.percentile_rank(50, 101) == 50

  puts "      std.data.csv + std.math.stats PASS"
end

def test_algo
  puts "[4/6] Testing std.col.algo (generic sort!, binary_search, Kadane, Levenshtein) ..."

  # Verified kernels
  assert algo.bsearch_midpoint(10, 20) == 15
  assert algo.merge_end(10, 8, 15) == 15
  assert algo.min3_i64(9, 2, 5) == 2

  # Sort 250 pseudo-random Int64s
  n = 250
  arr = Array[Int64].with_capacity(n)
  state = 1234567
  orig_sum = 0
  i = 0
  while i < n
    state = (state * 1103515245 + 12345) % 2147483647
    val = (state % 1000) - 500
    arr.push!(val)
    orig_sum += val
    i += 1
  end
  assert !algo.sorted?(arr)
  algo.sort!(mut arr)
  assert algo.sorted?(arr)
  assert arr.sum == orig_sum

  # Edge cases: all-equal 64 items & reverse-sorted 64 items
  eq_arr = Array[Int64].with_capacity(64)
  rev_arr = Array[Int64].with_capacity(64)
  i = 0
  while i < 64
    eq_arr.push!(7)
    rev_arr.push!(64 - i)
    i += 1
  end
  algo.sort!(mut eq_arr)
  algo.sort!(mut rev_arr)
  assert algo.sorted?(eq_arr) && eq_arr[0] == 7 && eq_arr[63] == 7
  assert algo.sorted?(rev_arr) && rev_arr[0] == 1 && rev_arr[63] == 64

  # Sort 220 Float64s
  farr = Array[Float64].with_capacity(220)
  i = 0
  while i < 220
    state = (state * 1103515245 + 12345) % 2147483647
    farr.push!((state % 10000).to_f64 / 100.0 - 50.0)
    i += 1
  end
  algo.sort!(mut farr)
  assert algo.sorted?(farr)

  # Sort 40 Strings
  words = Array[String].with_capacity(40)
  base_words = ["zebra", "apple", "mango", "banana", "cherry", "date", "fig", "grape", "kiwi", "lemon"]
  i = 0
  while i < 40
    words.push!("#{base_words[(i * 7 + 3) % 10]}_#{40 - i}")
    i += 1
  end
  algo.sort!(mut words)
  assert algo.sorted?(words)
  assert words[0].starts_with?("apple_")
  assert words[39].starts_with?("zebra_")

  # Binary search, lower_bound, upper_bound, dedup!
  s = [1, 2, 2, 2, 5, 7, 7, 10]
  assert algo.binary_search(s, 5).unwrap_or(-1) == 4
  assert algo.binary_search(s, 6).none?
  assert algo.lower_bound(s, 2) == 1
  assert algo.upper_bound(s, 2) == 4
  assert algo.lower_bound(s, 6) == 5
  assert algo.upper_bound(s, 10) == 8

  algo.dedup!(mut s)
  assert array.join(s, ",") == "1,2,5,7,10"

  # Kadane
  assert math.approx_eq?(algo.kadane_f64([-2.0, 1.0, -3.0, 4.0, -1.0, 2.0, 1.0, -5.0, 4.0]), 6.0, 0.000001)
  assert math.approx_eq?(algo.kadane_f64([-8.0, -3.0, -6.0, -2.0, -5.0]), -2.0, 0.000001)

  # Levenshtein distance
  assert algo.levenshtein("kitten", "sitting") == 3
  assert algo.levenshtein("saturday", "sunday") == 3
  assert algo.levenshtein("demantoid", "demantoid") == 0
  assert algo.levenshtein("", "abc") == 3
  assert algo.levenshtein("abc", "") == 3

  puts "      std.col.algo PASS"
end

def test_linalg
  puts "[5/6] Testing std.math.linalg (Vectors, ML Activations, Matrix matmul/det/transpose) ..."

  # Verified indexing kernels
  assert linalg.mat_index(2, 1, 3, 4) == 9
  assert linalg.mat_transpose_index(2, 1, 3, 4) == 5

  # Vectors
  u = [3.0, 4.0]
  v = [6.0, 8.0]
  w = [-4.0, 3.0]
  assert math.approx_eq?(linalg.dot(u, v), 50.0, 0.000001)
  assert math.approx_eq?(linalg.l1_norm([-3.0, 4.0]), 7.0, 0.000001)
  assert math.approx_eq?(linalg.l2_norm(u), 5.0, 0.000001)
  un = linalg.normalize(u)
  assert math.approx_eq?(linalg.l2_norm(un), 1.0, 0.000001)
  assert math.approx_eq?(un[0], 0.6, 0.000001)
  assert math.approx_eq?(un[1], 0.8, 0.000001)

  assert math.approx_eq?(linalg.cosine_sim(u, v), 1.0, 0.000001)
  assert math.approx_eq?(linalg.cosine_sim(u, w), 0.0, 0.000001)
  assert math.approx_eq?(linalg.cosine_sim(u, linalg.vec_scale(u, -2.0)), -1.0, 0.000001)
  assert math.approx_eq?(linalg.euclidean_dist([0.0, 0.0], [3.0, 4.0]), 5.0, 0.000001)

  va = linalg.vec_add([1.0, 2.0], [3.0, 4.0])
  vs = linalg.vec_sub([5.0, 7.0], [2.0, 3.0])
  assert math.approx_eq?(va[0], 4.0, 0.000001) && math.approx_eq?(va[1], 6.0, 0.000001)
  assert math.approx_eq?(vs[0], 3.0, 0.000001) && math.approx_eq?(vs[1], 4.0, 0.000001)
  assert linalg.argmax([1.0, 9.5, 3.2, 9.4]) == 1
  assert linalg.argmin([1.0, -4.5, 3.2, 0.0]) == 1

  # ML Activations (with numerical stability check on large logits)
  assert math.approx_eq?(linalg.sigmoid(0.0), 0.5, 0.000001)
  assert math.approx_eq?(linalg.sigmoid(100.0), 1.0, 0.000001)
  assert math.approx_eq?(linalg.sigmoid(-100.0), 0.0, 0.000001)
  assert linalg.relu(-3.5) == 0.0
  assert linalg.relu(4.2) == 4.2

  sm1 = linalg.softmax([1.0, 2.0, 3.0])
  sm2 = linalg.softmax([1001.0, 1002.0, 1003.0])
  assert math.approx_eq?(array.sum_f64(sm1), 1.0, 0.000001)
  assert math.approx_eq?(sm1[0], sm2[0], 0.000001)
  assert math.approx_eq?(sm1[2], sm2[2], 0.000001)
  assert linalg.argmax(sm1) == 2

  # Dense Matrix operations
  a = Matrix.from_data(2, 3, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0])
  b = Matrix.from_data(3, 2, [7.0, 8.0, 9.0, 10.0, 11.0, 12.0])
  c = linalg.matmul(a, b) or return 1
  assert c.rows == 2 && c.cols == 2
  assert math.approx_eq?(c.get(0, 0), 58.0, 0.000001)
  assert math.approx_eq?(c.get(0, 1), 64.0, 0.000001)
  assert math.approx_eq?(c.get(1, 0), 139.0, 0.000001)
  assert math.approx_eq?(c.get(1, 1), 154.0, 0.000001)
  assert math.approx_eq?(c.trace, 212.0, 0.000001)
  assert math.approx_eq?(linalg.det_2x2(c), 58.0 * 154.0 - 64.0 * 139.0, 0.000001)

  # Identity multiplication: A * I3 == A
  eye3 = Matrix.identity(3)
  assert math.approx_eq?(eye3.trace, 3.0, 0.000001)
  ai = linalg.matmul(a, eye3) or return 1
  assert math.approx_eq?(ai.get(0, 2), 3.0, 0.000001)
  assert math.approx_eq?(ai.get(1, 0), 4.0, 0.000001)

  # Transpose & matvec & add & scale
  at = a.transpose
  assert at.rows == 3 && at.cols == 2
  assert math.approx_eq?(at.get(2, 0), 3.0, 0.000001)
  assert math.approx_eq?(at.get(1, 1), 5.0, 0.000001)

  mv = linalg.matvec(a, [1.0, 0.0, -1.0]) or return 1
  assert math.approx_eq?(mv[0], -2.0, 0.000001)
  assert math.approx_eq?(mv[1], -2.0, 0.000001)

  m2 = Matrix.zeros(2, 2)
  m2.set!(0, 0, 3.0)
  m2.set!(1, 1, 4.0)
  assert math.approx_eq?(m2.frobenius_norm, 5.0, 0.000001)
  m2_sum = m2.add(m2.scale(2.0)) or return 1
  assert math.approx_eq?(m2_sum.get(0, 0), 9.0, 0.000001)
  assert math.approx_eq?(m2_sum.get(1, 1), 12.0, 0.000001)

  # 3x3 determinant: det([[6,1,1],[4,-2,5],[2,8,7]]) = -306
  m3 = Matrix.from_data(3, 3, [6.0, 1.0, 1.0, 4.0, -2.0, 5.0, 2.0, 8.0, 7.0])
  assert math.approx_eq?(linalg.det_3x3(m3), -306.0, 0.000001)

  puts "      std.math.linalg PASS"
end

def main -> Int64
  puts "=== Demantoid Stdlib: Data Science & Algorithms Suite ==="
  test_math
  test_array
  test_csv_and_stats
  test_algo
  test_linalg
  puts "[6/6] ALL std-datasci assertions PASSED!"
  0
end
