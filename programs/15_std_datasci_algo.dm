# Programa 15: Data Science, Math, Stats, Linear Algebra, Algorithms & RFC 4180 CSV Suite
# Tests ALL 6 std-datasci modules end-to-end:
#   std.math, std.array, std.csv, std.algo, std.stats, std.linalg

module StdDatasciAlgoSuite
import std.math
import std.array
import std.csv
import std.algo
import std.stats
import std.linalg

def test_math
  puts "[1/6] Testing std.math ..."

  # Verified integer kernels
  assert abs_i64(-99) == 99
  assert min_i64(12, -5) == -5
  assert max_i64(12, -5) == 12
  assert clamp_i64(150, 0, 100) == 100
  assert safe_div(43, 5) == 8
  assert sign_i64(-7) == -1
  assert sign_i64(0) == 0
  assert sign_i64(42) == 1

  assert div_ceil_i64(0, 5) == 0
  assert div_ceil_i64(10, 3) == 4
  assert div_ceil_i64(9, 3) == 3
  assert mod_euclid(-1, 5) == 4
  assert mod_euclid(-7, 5) == 3
  assert mod_euclid(7, 5) == 2
  assert midpoint_i64(10, 20) == 15
  assert midpoint_i64(-10, 10) == 0

  assert saturating_add_i64(Int64::MAX - 5, 100) == Int64::MAX
  assert saturating_add_i64(Int64::MIN + 5, -100) == Int64::MIN
  assert saturating_add_i64(40, 2) == 42
  assert saturating_sub_i64(Int64::MIN + 3, 50) == Int64::MIN
  assert saturating_sub_i64(Int64::MAX - 3, -50) == Int64::MAX
  assert saturating_sub_i64(100, 58) == 42

  assert sum_range_fast(1, 100) == 5050
  assert sum_range_fast(10, 5) == 0
  assert sum_range(1, 1000) == 500500
  assert sum_range(-5, 5) == 0
  assert sum_range(-10, -1) == -55

  # Number theory
  assert gcd(48, 18) == 6
  assert lcm(12, 18) == 36
  assert pow_i64(2, 10) == 1024
  assert isqrt(200) == 14
  assert math_factorial(0) == 1
  assert math_factorial(1) == 1
  assert math_factorial(6) == 720
  assert math_factorial(12) == 479001600
  assert math_binomial(10, 3) == 120
  assert math_binomial(20, 10) == 184756
  assert math_binomial(5, 6) == 0

  assert !math_is_prime?(0)
  assert !math_is_prime?(1)
  assert math_is_prime?(2)
  assert math_is_prime?(3)
  assert !math_is_prime?(4)
  assert math_is_prime?(97)
  assert !math_is_prime?(91)
  assert math_is_prime?(7919)

  # Float64 math suite
  assert approx_eq?(math_tau, 2.0 * math_pi, 0.0000001)
  assert approx_eq?(sqrt_f64(2.0), 1.41421356, 0.000001)
  assert approx_eq?(cbrt_f64(27.0), 3.0, 0.000001)
  assert approx_eq?(sin_f64(math_pi / 2.0), 1.0, 0.000001)
  assert approx_eq?(cos_f64(math_pi), -1.0, 0.000001)
  assert approx_eq?(tan_f64(math_pi / 4.0), 1.0, 0.000001)
  assert approx_eq?(atan2_f64(1.0, 1.0), math_pi / 4.0, 0.000001)
  assert approx_eq?(ln_f64(exp_f64(2.5)), 2.5, 0.000001)
  assert approx_eq?(ln_f64(math_e), 1.0, 0.000001)
  assert approx_eq?(log2_f64(1024.0), 10.0, 0.000001)
  assert approx_eq?(log10_f64(1000.0), 3.0, 0.000001)
  assert approx_eq?(pow_f64(2.0, 8.0), 256.0, 0.000001)
  assert approx_eq?(fmod_f64(7.5, 2.0), 1.5, 0.000001)
  assert floor_f64(3.9) == 3.0
  assert ceil_f64(3.1) == 4.0
  assert round_f64(3.6) == 4.0
  assert abs_f64(-4.25) == 4.25
  assert min_f64(1.5, -2.5) == -2.5
  assert max_f64(1.5, -2.5) == 1.5
  assert clamp_f64(12.0, 0.0, 10.0) == 10.0
  assert approx_eq?(lerp_f64(10.0, 20.0, 0.25), 12.5, 0.000001)
  assert approx_eq?(rad_to_deg(deg_to_rad(180.0)), 180.0, 0.000001)
  assert is_finite?(42.0)
  assert !is_nan?(42.0)
  assert fmt_f64(3.14159, 2) == "3.14"

  puts "      std.math PASS"
end

def test_array
  puts "[2/6] Testing std.array ..."

  empty_i = Array[Int64].new
  assert array_min_i64_or(empty_i, -1) == -1
  assert array_max_i64_or(empty_i, 999) == 999

  xs = [5, 2, 9, 2, 7, 5, 1]
  assert array_min_i64(xs) == 1
  assert array_max_i64(xs) == 9
  assert array_product_i64([2, 3, 4, 5]) == 120
  assert array_include_i64?(xs, 9)
  assert !array_include_i64?(xs, 42)
  assert array_index_i64(xs, 9) == 2
  assert array_index_i64(xs, 99) == -1

  taken = array_take_i64(xs, 3)
  assert join_i64(taken, ",") == "5,2,9"
  dropped = array_drop_i64(xs, 4)
  assert join_i64(dropped, ",") == "7,5,1"
  sliced = array_slice_i64(xs, 2, 3)
  assert join_i64(sliced, ",") == "9,2,7"
  u = array_uniq_i64(xs)
  assert join_i64(u, ",") == "5,2,9,7,1"
  cat = array_concat_i64([1, 2], [3, 4])
  assert join_i64(cat, "-") == "1-2-3-4"
  rev = array_reverse_copy_i64([10, 20, 30])
  assert join_i64(rev, ",") == "30,20,10"

  r = range_array(1, 5)
  assert r.size.to_int == 5
  assert approx_eq?(array_avg_f64(r), 3.0, 0.000001)

  strs = Array[String].new
  strs.push!("ruby")
  strs.push!("rust")
  strs.push!("ruby")
  strs.push!("lean")
  assert array_include_str?(strs, "lean")
  assert array_index_str(strs, "rust") == 1
  assert array_index_str(strs, "go") == -1
  us = array_uniq_str(strs)
  assert join_strings(us, " | ") == "ruby | rust | lean"

  fs = array_fill_f64(4, 2.5)
  assert approx_eq?(array_sum_f64(fs), 10.0, 0.000001)
  ls = array_linspace(0.0, 1.0, 5)
  assert ls.size.to_int == 5
  assert approx_eq?(array_min_f64(ls), 0.0, 0.000001)
  assert approx_eq?(array_max_f64(ls), 1.0, 0.000001)
  assert approx_eq?(ls[2], 0.5, 0.000001)
  assert join_f64(ls, ",", 2) == "0.00,0.25,0.50,0.75,1.00"

  puts "      std.array PASS"
end

def test_csv_and_stats
  puts "[3/6] Testing std.csv + std.stats pipeline ..."

  # Multiline RFC 4180 CSV with quoted embedded newlines, commas & escaped quotes
  csv_doc = "id,label,x,y,note\n1,\"alpha, 1\",1.0,3.5,\"Line 1\nLine 2\"\n2,beta,2.0,6.0,\"Quoted \"\"ok\"\"\"\n3,gamma,3.0,8.5,plain\n4,delta,4.0,11.0,plain\n5,epsilon,5.0,13.5,last\n"

  rows = csv_rows(csv_doc)
  assert rows.size.to_int == 6
  assert csv_row_count(csv_doc) == 6

  hdrs = csv_headers(csv_doc)
  assert hdrs.size.to_int == 5
  assert hdrs[0] == "id"
  assert hdrs[2] == "x"
  assert hdrs[4] == "note"

  # Zero-copy lookups
  assert csv_cell(csv_doc, 1, 1) == "alpha, 1"
  assert csv_cell(csv_doc, 1, 4) == "Line 1\nLine 2"
  assert csv_get_by_header(csv_doc, 0, "note") == "Line 1\nLine 2"
  assert csv_get_by_header(csv_doc, 1, "note") == "Quoted \"ok\""
  assert csv_get_by_header(csv_doc, 4, "label") == "epsilon"

  # Typed column extraction
  ids = csv_column_i64(csv_doc, "id")
  assert ids.size.to_int == 5
  assert ids[0] == 1 && ids[4] == 5
  labels = csv_column_str(csv_doc, "label")
  assert labels[0] == "alpha, 1" && labels[3] == "delta"
  xs = csv_column_f64(csv_doc, "x")
  ys = csv_column_f64(csv_doc, "y")
  assert xs.size.to_int == 5 && ys.size.to_int == 5

  # CsvBuilder & csv_join_row_with round-trip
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
  assert csv_row_count(built) == 2
  assert csv_get_by_header(built, 0, "name") == "Ada, Lovelace"
  assert csv_get_by_header(built, 0, "bio") == "First \"programmer\"\n1843"
  assert csv_join_row_with(r0, ";") == "name;bio"
  assert csv_quote("plain") == "plain"
  assert csv_quote("a,b") == "\"a,b\""

  # Feed CSV Float64 columns directly into std.stats!
  w = WelfordStats.new
  i = 0
  while i < ys.size.to_int
    w.push!(ys[i])
    i += 1
  end
  assert w.count == 5
  assert approx_eq?(w.mean, 8.5, 0.000001)
  assert approx_eq?(w.variance, 12.5, 0.000001)
  assert approx_eq?(w.sample_variance, 15.625, 0.000001)
  assert approx_eq?(w.stddev, sqrt_f64(12.5), 0.000001)
  assert approx_eq?(w.sample_stddev, sqrt_f64(15.625), 0.000001)

  assert approx_eq?(stat_mean(xs), 3.0, 0.000001)
  assert approx_eq?(stat_median(xs), 3.0, 0.000001)
  assert approx_eq?(stat_variance(xs), 2.0, 0.000001)
  assert approx_eq?(stat_sample_variance(xs), 2.5, 0.000001)
  assert approx_eq?(stat_stddev(xs), sqrt_f64(2.0), 0.000001)
  assert approx_eq?(stat_sample_stddev(xs), sqrt_f64(2.5), 0.000001)
  assert approx_eq?(stat_quantile(xs, 0.25), 2.0, 0.000001)
  assert approx_eq?(stat_quantile(xs, 0.75), 4.0, 0.000001)
  assert approx_eq?(stat_iqr(xs), 2.0, 0.000001)

  s5 = stat_summary(ys)
  assert s5.count == 5
  assert approx_eq?(s5.min, 3.5, 0.000001)
  assert approx_eq?(s5.median, 8.5, 0.000001)
  assert approx_eq?(s5.max, 13.5, 0.000001)
  assert approx_eq?(s5.mean, 8.5, 0.000001)

  # Exact OLS linear regression: y = 2.5 * x + 1.0
  assert approx_eq?(stat_covariance(xs, ys), 6.25, 0.000001)
  assert approx_eq?(stat_pearson_corr(xs, ys), 1.0, 0.000001)
  fit = stat_linear_regression(xs, ys)
  assert approx_eq?(fit.slope, 2.5, 0.000001)
  assert approx_eq?(fit.intercept, 1.0, 0.000001)
  assert approx_eq?(fit.r2, 1.0, 0.000001)

  # Feature engineering & time series
  zs = stat_z_scores(xs)
  assert approx_eq?(stat_mean(zs), 0.0, 0.000001)
  assert approx_eq?(stat_stddev(zs), 1.0, 0.000001)

  mm = stat_min_max_scale(xs)
  assert approx_eq?(mm[0], 0.0, 0.000001)
  assert approx_eq?(mm[2], 0.5, 0.000001)
  assert approx_eq?(mm[4], 1.0, 0.000001)

  ma = stat_moving_avg(xs, 3)
  assert ma.size.to_int == stat_moving_avg_len(5, 3)
  assert approx_eq?(ma[0], 2.0, 0.000001)
  assert approx_eq?(ma[1], 3.0, 0.000001)
  assert approx_eq?(ma[2], 4.0, 0.000001)

  ema = stat_ema([10.0, 20.0, 30.0], 0.5)
  assert approx_eq?(ema[0], 10.0, 0.000001)
  assert approx_eq?(ema[1], 15.0, 0.000001)
  assert approx_eq?(ema[2], 22.5, 0.000001)

  hist = stat_histogram([0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0], 5)
  assert hist.size.to_int == 5
  assert hist.sum == 11
  assert stat_histogram_bucket(500, 1000, 10) == 5
  assert stat_percentile_rank(50, 101) == 50

  puts "      std.csv + std.stats PASS"
end

def test_algo
  puts "[4/6] Testing std.algo (250+ items sort, bsearch, quickselect, Kadane, Levenshtein) ..."

  # Verified kernels
  assert bsearch_midpoint(10, 20) == 15
  assert bsearch_window_len(10, 25) == 15
  assert algo_swap_sum_preserved(123, 456) == 579

  # Sort 250 pseudo-random Int64s (triggers iterative quicksort + insertion cutoff!)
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
  assert !sorted_i64?(arr)
  sort_i64!(mut arr)
  assert sorted_i64?(arr)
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
  sort_i64!(mut eq_arr)
  sort_i64!(mut rev_arr)
  assert sorted_i64?(eq_arr) && eq_arr[0] == 7 && eq_arr[63] == 7
  assert sorted_i64?(rev_arr) && rev_arr[0] == 1 && rev_arr[63] == 64

  # Sort 220 Float64s
  farr = Array[Float64].with_capacity(220)
  i = 0
  while i < 220
    state = (state * 1103515245 + 12345) % 2147483647
    farr.push!((state % 10000).to_f64 / 100.0 - 50.0)
    i += 1
  end
  sort_f64!(mut farr)
  assert sorted_f64?(farr)
  # Check kth_smallest_f64 matches sorted array
  unsorted_f = [9.5, 1.2, 7.8, 3.4, 5.6, 2.1, 8.9, 4.3, 6.7, 0.5]
  assert approx_eq?(kth_smallest_f64(unsorted_f, 0), 0.5, 0.000001)
  assert approx_eq?(kth_smallest_f64(unsorted_f, 4), 4.3, 0.000001)
  assert approx_eq?(kth_smallest_f64(unsorted_f, 9), 9.5, 0.000001)

  # Sort 40 Strings (tests both quicksort partition and insertion cutoff on Strings!)
  words = Array[String].with_capacity(40)
  base_words = ["zebra", "apple", "mango", "banana", "cherry", "date", "fig", "grape", "kiwi", "lemon"]
  i = 0
  while i < 40
    words.push!("#{base_words[(i * 7 + 3) % 10]}_#{40 - i}")
    i += 1
  end
  sort_str!(mut words)
  assert sorted_str?(words)
  assert words[0].starts_with?("apple_")
  assert words[39].starts_with?("zebra_")

  # Binary search, lower_bound, upper_bound, dedup_sorted_i64!
  s = [1, 2, 2, 2, 5, 7, 7, 10]
  idx5 = bsearch_i64(s, 5)
  assert idx5 == 4
  assert bsearch_i64(s, 6) == -1
  assert lower_bound_i64(s, 2) == 1
  assert upper_bound_i64(s, 2) == 4
  assert lower_bound_i64(s, 6) == 5
  assert upper_bound_i64(s, 10) == 8

  dedup_sorted_i64!(mut s)
  assert join_i64(s, ",") == "1,2,5,7,10"

  # Prefix sums & Kadane
  ps = prefix_sum_i64([1, 2, 3, 4, 5])
  assert join_i64(ps, ",") == "1,3,6,10,15"
  psf = prefix_sum_f64([0.5, 1.5, 2.0])
  assert approx_eq?(psf[2], 4.0, 0.000001)

  assert kadane_max_subarray([-2, 1, -3, 4, -1, 2, 1, -5, 4]) == 6
  assert kadane_max_subarray([-8, -3, -6, -2, -5]) == -2

  # Levenshtein distance
  assert levenshtein_dist("kitten", "sitting") == 3
  assert levenshtein_dist("saturday", "sunday") == 3
  assert levenshtein_dist("demantoid", "demantoid") == 0
  assert levenshtein_dist("", "abc") == 3
  assert levenshtein_dist("abc", "") == 3

  puts "      std.algo PASS"
end

def test_linalg
  puts "[5/6] Testing std.linalg (Vectors, ML Activations, Matrix matmul/det/transpose) ..."

  # Verified indexing kernels
  assert mat_index(2, 1, 3, 4) == 9
  assert mat_transpose_index(2, 1, 3, 4) == 5
  assert mat_total_elems(3, 4) == 12
  assert mat_can_mul?(3, 3)
  assert !mat_can_mul?(3, 4)

  # Vectors
  u = [3.0, 4.0]
  v = [6.0, 8.0]
  w = [-4.0, 3.0]
  assert approx_eq?(vec_dot(u, v), 50.0, 0.000001)
  assert approx_eq?(vec_norm_l1([-3.0, 4.0]), 7.0, 0.000001)
  assert approx_eq?(vec_norm_l2(u), 5.0, 0.000001)
  un = vec_normalize(u)
  assert approx_eq?(vec_norm_l2(un), 1.0, 0.000001)
  assert approx_eq?(un[0], 0.6, 0.000001)
  assert approx_eq?(un[1], 0.8, 0.000001)

  assert approx_eq?(vec_cosine_sim(u, v), 1.0, 0.000001)
  assert approx_eq?(vec_cosine_sim(u, w), 0.0, 0.000001)
  assert approx_eq?(vec_cosine_sim(u, vec_scale(u, -2.0)), -1.0, 0.000001)
  assert approx_eq?(vec_euclidean_dist([0.0, 0.0], [3.0, 4.0]), 5.0, 0.000001)

  va = vec_add([1.0, 2.0], [3.0, 4.0])
  vs = vec_sub([5.0, 7.0], [2.0, 3.0])
  assert approx_eq?(va[0], 4.0, 0.000001) && approx_eq?(va[1], 6.0, 0.000001)
  assert approx_eq?(vs[0], 3.0, 0.000001) && approx_eq?(vs[1], 4.0, 0.000001)
  assert vec_argmax([1.0, 9.5, 3.2, 9.4]) == 1
  assert vec_argmin([1.0, -4.5, 3.2, 0.0]) == 1

  # ML Activations (with numerical stability check on large logits)
  assert approx_eq?(ml_sigmoid(0.0), 0.5, 0.000001)
  assert approx_eq?(ml_sigmoid(100.0), 1.0, 0.000001)
  assert approx_eq?(ml_sigmoid(-100.0), 0.0, 0.000001)
  assert ml_relu(-3.5) == 0.0
  assert ml_relu(4.2) == 4.2

  sm1 = vec_softmax([1.0, 2.0, 3.0])
  sm2 = vec_softmax([1001.0, 1002.0, 1003.0])
  assert approx_eq?(array_sum_f64(sm1), 1.0, 0.000001)
  assert approx_eq?(sm1[0], sm2[0], 0.000001)
  assert approx_eq?(sm1[2], sm2[2], 0.000001)
  assert vec_argmax(sm1) == 2

  # Dense Matrix operations
  a = Matrix.from_data(2, 3, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0])
  b = Matrix.from_data(3, 2, [7.0, 8.0, 9.0, 10.0, 11.0, 12.0])
  c = matmul(a, b)
  assert c.rows == 2 && c.cols == 2
  # [1*7+2*9+3*11, 1*8+2*10+3*12] = [58, 64]
  # [4*7+5*9+6*11, 4*8+5*10+6*12] = [139, 154]
  assert approx_eq?(c.at(0, 0), 58.0, 0.000001)
  assert approx_eq?(c.at(0, 1), 64.0, 0.000001)
  assert approx_eq?(c.at(1, 0), 139.0, 0.000001)
  assert approx_eq?(c.at(1, 1), 154.0, 0.000001)
  assert approx_eq?(c.trace, 212.0, 0.000001)
  assert approx_eq?(mat_det_2x2(c), 58.0 * 154.0 - 64.0 * 139.0, 0.000001)

  # Identity multiplication: A * I3 == A
  eye3 = Matrix.identity(3)
  assert approx_eq?(eye3.trace, 3.0, 0.000001)
  ai = matmul(a, eye3)
  assert approx_eq?(ai.at(0, 2), 3.0, 0.000001)
  assert approx_eq?(ai.at(1, 0), 4.0, 0.000001)

  # Transpose & mat_vec_mul & mat_add & mat_scale
  at = a.transpose
  assert at.rows == 3 && at.cols == 2
  assert approx_eq?(at.at(2, 0), 3.0, 0.000001)
  assert approx_eq?(at.at(1, 1), 5.0, 0.000001)

  mv = mat_vec_mul(a, [1.0, 0.0, -1.0])
  assert approx_eq?(mv[0], -2.0, 0.000001)
  assert approx_eq?(mv[1], -2.0, 0.000001)

  m2 = Matrix.zeros(2, 2)
  m2.set!(0, 0, 3.0)
  m2.set!(1, 1, 4.0)
  assert approx_eq?(m2.frobenius_norm, 5.0, 0.000001)
  m2_sum = mat_add(m2, mat_scale(m2, 2.0))
  assert approx_eq?(m2_sum.at(0, 0), 9.0, 0.000001)
  assert approx_eq?(m2_sum.at(1, 1), 12.0, 0.000001)

  # 3x3 determinant: det([[6,1,1],[4,-2,5],[2,8,7]]) = -306
  m3 = Matrix.from_data(3, 3, [6.0, 1.0, 1.0, 4.0, -2.0, 5.0, 2.0, 8.0, 7.0])
  assert approx_eq?(mat_det_3x3(m3), -306.0, 0.000001)

  puts "      std.linalg PASS"
end

def main -> Int64
  puts "=== Demantoid Stdlib v1.0: Data Science & Algorithms Suite ==="
  test_math
  test_array
  test_csv_and_stats
  test_algo
  test_linalg
  puts "[6/6] ALL std-datasci assertions PASSED!"
  0
end
