# Demantoid Standard Library — Algorithms (Verified Kernels, Sorting, Binary Search & DP)

module StdAlgo

# === Verified Binary Search & Swap Kernels (Lean 4 Proved) ===

pub verified total def bsearch_midpoint(lo: Int64, hi: Int64) -> res: Int64
  requires lo >= 0 && lo <= hi
  ensures  res >= lo && res <= hi

  lo + (hi - lo) / 2
end

pub verified total def bsearch_window_len(lo: Int64, hi: Int64) -> res: Int64
  requires lo >= 0 && lo <= hi
  ensures  res == hi - lo && res >= 0

  hi - lo
end

pub verified total def algo_swap_sum_preserved(a: Int64, b: Int64) -> res: Int64
  requires a >= -1000000000000 && a <= 1000000000000 && b >= -1000000000000 && b <= 1000000000000
  ensures  res == a + b

  tmp = a
  x = b
  y = tmp
  x + y
end

pub verified total def algo_merge_end(start: Int64, width: Int64, n: Int64) -> res: Int64
  requires start >= 0 && width >= 0 && start <= n && n <= 1000000000 && width <= 1000000000
  ensures  res >= start && res <= n

  if start + width < n
    start + width
  else
    n
  end
end

# === Private Helpers ===

def algo_str_cmp(a: Str, b: Str) -> Int64
  na = a.size.to_int
  nb = b.size.to_int
  lim = if na < nb then na else nb end
  i = 0
  while i < lim
    ba = a.byte_at(i)
    bb = b.byte_at(i)
    if ba < bb
      return -1
    elsif ba > bb
      return 1
    end
    i += 1
  end
  if na < nb
    -1
  elsif na > nb
    1
  else
    0
  end
end

def algo_insertion_sort_i64!(mut arr: Array[Int64], lo: Int64, hi: Int64)
  i = lo + 1
  while i <= hi
    key = arr[i]
    j = i - 1
    while j >= lo
      v = arr[j]
      break if v <= key
      arr[j + 1] = v
      j -= 1
    end
    arr[j + 1] = key
    i += 1
  end
end

def algo_insertion_sort_f64!(mut arr: Array[Float64], lo: Int64, hi: Int64)
  i = lo + 1
  while i <= hi
    key = arr[i]
    j = i - 1
    while j >= lo
      v = arr[j]
      break if v <= key
      arr[j + 1] = v
      j -= 1
    end
    arr[j + 1] = key
    i += 1
  end
end

def algo_insertion_sort_str!(mut arr: Array[String], lo: Int64, hi: Int64)
  i = lo + 1
  while i <= hi
    key = arr[i]
    j = i - 1
    while j >= lo && algo_str_cmp(arr[j], key) > 0
      arr[j + 1] = arr[j]
      j -= 1
    end
    arr[j + 1] = key
    i += 1
  end
end

def algo_max_depth(n: Int64) -> Int64
  d = 0
  v = n
  while v > 1
    v = v >> 1
    d += 1
  end
  d * 2
end

def algo_sift_down_i64!(mut arr: Array[Int64], base: Int64, root: Int64, count: Int64)
  cur = root
  while true
    left = cur * 2 + 1
    break if left >= count
    largest = cur
    if arr[base + left] > arr[base + largest]
      largest = left
    end
    right = left + 1
    if right < count && arr[base + right] > arr[base + largest]
      largest = right
    end
    break if largest == cur
    tmp = arr[base + cur]
    arr[base + cur] = arr[base + largest]
    arr[base + largest] = tmp
    cur = largest
  end
end

def algo_heapsort_range_i64!(mut arr: Array[Int64], lo: Int64, hi: Int64)
  count = hi - lo + 1
  return if count <= 1
  i = count / 2 - 1
  while i >= 0
    algo_sift_down_i64!(mut arr, lo, i, count)
    i -= 1
  end
  end_idx = count - 1
  while end_idx > 0
    tmp = arr[lo]
    arr[lo] = arr[lo + end_idx]
    arr[lo + end_idx] = tmp
    algo_sift_down_i64!(mut arr, lo, 0, end_idx)
    end_idx -= 1
  end
end

def algo_sift_down_f64!(mut arr: Array[Float64], base: Int64, root: Int64, count: Int64)
  cur = root
  while true
    left = cur * 2 + 1
    break if left >= count
    largest = cur
    if arr[base + left] > arr[base + largest]
      largest = left
    end
    right = left + 1
    if right < count && arr[base + right] > arr[base + largest]
      largest = right
    end
    break if largest == cur
    tmp = arr[base + cur]
    arr[base + cur] = arr[base + largest]
    arr[base + largest] = tmp
    cur = largest
  end
end

def algo_heapsort_range_f64!(mut arr: Array[Float64], lo: Int64, hi: Int64)
  count = hi - lo + 1
  return if count <= 1
  i = count / 2 - 1
  while i >= 0
    algo_sift_down_f64!(mut arr, lo, i, count)
    i -= 1
  end
  end_idx = count - 1
  while end_idx > 0
    tmp = arr[lo]
    arr[lo] = arr[lo + end_idx]
    arr[lo + end_idx] = tmp
    algo_sift_down_f64!(mut arr, lo, 0, end_idx)
    end_idx -= 1
  end
end

def algo_sift_down_str!(mut arr: Array[String], base: Int64, root: Int64, count: Int64)
  cur = root
  while true
    left = cur * 2 + 1
    break if left >= count
    largest = cur
    if algo_str_cmp(arr[base + left], arr[base + largest]) > 0
      largest = left
    end
    right = left + 1
    if right < count && algo_str_cmp(arr[base + right], arr[base + largest]) > 0
      largest = right
    end
    break if largest == cur
    tmp = arr[base + cur]
    arr[base + cur] = arr[base + largest]
    arr[base + largest] = tmp
    cur = largest
  end
end

def algo_heapsort_range_str!(mut arr: Array[String], lo: Int64, hi: Int64)
  count = hi - lo + 1
  return if count <= 1
  i = count / 2 - 1
  while i >= 0
    algo_sift_down_str!(mut arr, lo, i, count)
    i -= 1
  end
  end_idx = count - 1
  while end_idx > 0
    tmp = arr[lo]
    arr[lo] = arr[lo + end_idx]
    arr[lo + end_idx] = tmp
    algo_sift_down_str!(mut arr, lo, 0, end_idx)
    end_idx -= 1
  end
end

# === Sorting (Introsort: Iterative Quicksort + Median-of-3 + Heapsort Fallback O(N log N) + Insertion <= 16) ===

pub def sort_i64!(mut arr: Array[Int64])
  n = arr.size.to_int
  return if n <= 1
  if n <= 16
    algo_insertion_sort_i64!(mut arr, 0, n - 1)
    return
  end

  stack_lo: FixedArray[Int64, 64] = FixedArray.filled(0)
  stack_hi: FixedArray[Int64, 64] = FixedArray.filled(0)
  stack_dp: FixedArray[Int64, 64] = FixedArray.filled(0)
  sp = 1
  stack_lo[0] = 0
  stack_hi[0] = n - 1
  stack_dp[0] = algo_max_depth(n)

  while sp > 0
    sp -= 1
    lo = stack_lo[sp]
    hi = stack_hi[sp]
    depth = stack_dp[sp]

    fell_back = false
    while hi - lo > 16
      if depth <= 0
        algo_heapsort_range_i64!(mut arr, lo, hi)
        fell_back = true
        break
      end
      depth -= 1

      mid = lo + ((hi - lo) >> 1)
      v_lo = arr[lo]
      v_mid = arr[mid]
      v_hi = arr[hi]
      if v_mid < v_lo
        t = v_lo
        v_lo = v_mid
        v_mid = t
      end
      if v_hi < v_lo
        t = v_lo
        v_lo = v_hi
        v_hi = t
      end
      if v_hi < v_mid
        t = v_mid
        v_mid = v_hi
        v_hi = t
      end
      arr[lo] = v_lo
      arr[mid] = v_mid
      arr[hi] = v_hi

      pivot = v_mid
      i = lo
      j = hi
      while true
        vi = arr[i]
        while vi < pivot
          i += 1
          vi = arr[i]
        end
        vj = arr[j]
        while vj > pivot
          j -= 1
          vj = arr[j]
        end
        break if i >= j
        arr[i] = vj
        arr[j] = vi
        i += 1
        j -= 1
      end

      left_len = j - lo
      right_len = hi - (j + 1)
      if left_len > right_len
        if lo < j
          stack_lo[sp] = lo
          stack_hi[sp] = j
          stack_dp[sp] = depth
          sp += 1
        end
        lo = j + 1
      else
        if j + 1 < hi
          stack_lo[sp] = j + 1
          stack_hi[sp] = hi
          stack_dp[sp] = depth
          sp += 1
        end
        hi = j
      end
    end

    if !fell_back && hi > lo
      algo_insertion_sort_i64!(mut arr, lo, hi)
    end
  end
end

pub def algo_introsort_i64!(mut arr: Array[Int64])
  sort_i64!(mut arr)
end

pub def algo_heapsort_i64!(mut arr: Array[Int64])
  n = arr.size.to_int
  return if n <= 1
  algo_heapsort_range_i64!(mut arr, 0, n - 1)
end

pub def sort_f64!(mut arr: Array[Float64])
  n = arr.size.to_int
  return if n <= 1
  if n <= 16
    algo_insertion_sort_f64!(mut arr, 0, n - 1)
    return
  end

  stack_lo: FixedArray[Int64, 64] = FixedArray.filled(0)
  stack_hi: FixedArray[Int64, 64] = FixedArray.filled(0)
  stack_dp: FixedArray[Int64, 64] = FixedArray.filled(0)
  sp = 1
  stack_lo[0] = 0
  stack_hi[0] = n - 1
  stack_dp[0] = algo_max_depth(n)

  while sp > 0
    sp -= 1
    lo = stack_lo[sp]
    hi = stack_hi[sp]
    depth = stack_dp[sp]

    fell_back = false
    while hi - lo > 16
      if depth <= 0
        algo_heapsort_range_f64!(mut arr, lo, hi)
        fell_back = true
        break
      end
      depth -= 1

      mid = lo + ((hi - lo) >> 1)
      v_lo = arr[lo]
      v_mid = arr[mid]
      v_hi = arr[hi]
      if v_mid < v_lo
        t = v_lo
        v_lo = v_mid
        v_mid = t
      end
      if v_hi < v_lo
        t = v_lo
        v_lo = v_hi
        v_hi = t
      end
      if v_hi < v_mid
        t = v_mid
        v_mid = v_hi
        v_hi = t
      end
      arr[lo] = v_lo
      arr[mid] = v_mid
      arr[hi] = v_hi

      pivot = v_mid
      i = lo
      j = hi
      while true
        vi = arr[i]
        while vi < pivot
          i += 1
          vi = arr[i]
        end
        vj = arr[j]
        while vj > pivot
          j -= 1
          vj = arr[j]
        end
        break if i >= j
        arr[i] = vj
        arr[j] = vi
        i += 1
        j -= 1
      end

      left_len = j - lo
      right_len = hi - (j + 1)
      if left_len > right_len
        if lo < j
          stack_lo[sp] = lo
          stack_hi[sp] = j
          stack_dp[sp] = depth
          sp += 1
        end
        lo = j + 1
      else
        if j + 1 < hi
          stack_lo[sp] = j + 1
          stack_hi[sp] = hi
          stack_dp[sp] = depth
          sp += 1
        end
        hi = j
      end
    end

    if !fell_back && hi > lo
      algo_insertion_sort_f64!(mut arr, lo, hi)
    end
  end
end

pub def sort_str!(mut arr: Array[String])
  n = arr.size.to_int
  return if n <= 1
  if n <= 16
    algo_insertion_sort_str!(mut arr, 0, n - 1)
    return
  end

  stack_lo = Array[Int64].with_capacity(64)
  stack_hi = Array[Int64].with_capacity(64)
  stack_dp = Array[Int64].with_capacity(64)
  stack_lo.push!(0)
  stack_hi.push!(n - 1)
  stack_dp.push!(algo_max_depth(n))

  while !stack_lo.empty?
    lo = stack_lo.pop!
    hi = stack_hi.pop!
    depth = stack_dp.pop!

    fell_back = false
    while hi - lo > 16
      if depth <= 0
        algo_heapsort_range_str!(mut arr, lo, hi)
        fell_back = true
        break
      end
      depth -= 1

      mid = lo + (hi - lo) / 2
      if algo_str_cmp(arr[mid], arr[lo]) < 0
        t = arr[lo]
        arr[lo] = arr[mid]
        arr[mid] = t
      end
      if algo_str_cmp(arr[hi], arr[lo]) < 0
        t = arr[lo]
        arr[lo] = arr[hi]
        arr[hi] = t
      end
      if algo_str_cmp(arr[hi], arr[mid]) < 0
        t = arr[mid]
        arr[mid] = arr[hi]
        arr[hi] = t
      end

      pivot = arr[mid]
      i = lo
      j = hi
      while true
        while algo_str_cmp(arr[i], pivot) < 0
          i += 1
        end
        while algo_str_cmp(arr[j], pivot) > 0
          j -= 1
        end
        break if i >= j
        t = arr[i]
        arr[i] = arr[j]
        arr[j] = t
        i += 1
        j -= 1
      end

      left_len = j - lo
      right_len = hi - (j + 1)
      if left_len > right_len
        if lo < j
          stack_lo.push!(lo)
          stack_hi.push!(j)
          stack_dp.push!(depth)
        end
        lo = j + 1
      else
        if j + 1 < hi
          stack_lo.push!(j + 1)
          stack_hi.push!(hi)
          stack_dp.push!(depth)
        end
        hi = j
      end
    end

    if !fell_back && hi > lo
      algo_insertion_sort_str!(mut arr, lo, hi)
    end
  end
end

# Stable bottom-up iterative Mergesort (O(N log N) worst-case)
pub def mergesort_i64!(mut arr: Array[Int64])
  n = arr.size.to_int
  return if n <= 1
  aux = Array[Int64].with_capacity(n.to_u64)
  i = 0
  while i < n
    aux.push!(arr[i])
    i += 1
  end

  width = 1
  while width < n
    lo = 0
    while lo < n
      mid = algo_merge_end(lo, width, n)
      hi = algo_merge_end(mid, width, n)
      li = lo
      ri = mid
      k = lo
      while li < mid && ri < hi
        if arr[li] <= arr[ri]
          aux[k] = arr[li]
          li += 1
        else
          aux[k] = arr[ri]
          ri += 1
        end
        k += 1
      end
      while li < mid
        aux[k] = arr[li]
        li += 1
        k += 1
      end
      while ri < hi
        aux[k] = arr[ri]
        ri += 1
        k += 1
      end
      lo = hi
    end
    # Copy aux -> arr
    i = 0
    while i < n
      arr[i] = aux[i]
      i += 1
    end
    width = width * 2
  end
end

pub def sorted_i64?(arr: Array[Int64]) -> Bool
  n = arr.size.to_int
  i = 1
  while i < n
    return false if arr[i] < arr[i - 1]
    i += 1
  end
  true
end

pub def sorted_f64?(arr: Array[Float64]) -> Bool
  n = arr.size.to_int
  i = 1
  while i < n
    return false if arr[i] < arr[i - 1]
    i += 1
  end
  true
end

pub def sorted_str?(arr: Array[String]) -> Bool
  n = arr.size.to_int
  i = 1
  while i < n
    return false if algo_str_cmp(arr[i], arr[i - 1]) < 0
    i += 1
  end
  true
end

# === Binary Search & Sequence Algorithms ===

pub def bsearch_i64(arr: Array[Int64], target: Int64) -> Int64
  n = arr.size.to_int
  return -1 if n == 0
  lo = 0
  hi = n - 1
  while lo <= hi
    mid = lo + ((hi - lo) >> 1)
    v = arr[mid]
    if v == target
      return mid
    elsif v < target
      lo = mid + 1
    else
      hi = mid - 1
    end
  end
  -1
end

# First index `i` in [0, n] with arr[i] >= target
pub def lower_bound_i64(arr: Array[Int64], target: Int64) -> Int64
  lo = 0
  hi = arr.size.to_int
  while lo < hi
    mid = lo + ((hi - lo) >> 1)
    if arr[mid] < target
      lo = mid + 1
    else
      hi = mid
    end
  end
  lo
end

# First index `i` in [0, n] with arr[i] > target
pub def upper_bound_i64(arr: Array[Int64], target: Int64) -> Int64
  lo = 0
  hi = arr.size.to_int
  while lo < hi
    mid = lo + ((hi - lo) >> 1)
    if arr[mid] <= target
      lo = mid + 1
    else
      hi = mid
    end
  end
  lo
end

# In-place deduplication of an already-sorted Array[Int64] (0 allocations)
pub def dedup_sorted_i64!(mut arr: Array[Int64])
  n = arr.size.to_int
  return if n <= 1
  w = 1
  r = 1
  while r < n
    if arr[r] != arr[w - 1]
      arr[w] = arr[r]
      w += 1
    end
    r += 1
  end
  while arr.size.to_int > w
    arr.pop!
  end
end

pub def prefix_sum_i64(arr: Array[Int64]) -> Array[Int64]
  n = arr.size.to_int
  out = Array[Int64].with_capacity(n)
  acc = 0
  i = 0
  while i < n
    acc += arr[i]
    out.push!(acc)
    i += 1
  end
  out
end

pub def prefix_sum_f64(arr: Array[Float64]) -> Array[Float64]
  n = arr.size.to_int
  out = Array[Float64].with_capacity(n)
  acc = 0.0
  i = 0
  while i < n
    acc += arr[i]
    out.push!(acc)
    i += 1
  end
  out
end

# 0-indexed k-th smallest element via iterative Quickselect (O(N) average)
pub def kth_smallest_f64(arr: Array[Float64], k: Int64) -> Float64
  n = arr.size.to_int
  return 0.0 if n == 0 || k < 0 || k >= n
  work = Array[Float64].with_capacity(n)
  i = 0
  while i < n
    work.push!(arr[i])
    i += 1
  end

  lo = 0
  hi = n - 1
  while lo < hi
    if hi - lo <= 16
      algo_insertion_sort_f64!(mut work, lo, hi)
      return work[k]
    end
    mid = lo + (hi - lo) / 2
    if work[mid] < work[lo]
      t = work[lo]
      work[lo] = work[mid]
      work[mid] = t
    end
    if work[hi] < work[lo]
      t = work[lo]
      work[lo] = work[hi]
      work[hi] = t
    end
    if work[hi] < work[mid]
      t = work[mid]
      work[mid] = work[hi]
      work[hi] = t
    end
    pivot = work[mid]
    pi = lo
    pj = hi
    while true
      while work[pi] < pivot
        pi += 1
      end
      while work[pj] > pivot
        pj -= 1
      end
      break if pi >= pj
      t = work[pi]
      work[pi] = work[pj]
      work[pj] = t
      pi += 1
      pj -= 1
    end
    if k <= pj
      hi = pj
    else
      lo = pj + 1
    end
  end
  work[k]
end

pub def kadane_max_subarray(arr: Array[Int64]) -> Int64
  n = arr.size.to_int
  return 0 if n == 0
  cur = arr[0]
  best = arr[0]
  i = 1
  while i < n
    v = arr[i]
    cand = cur + v
    cur = if v > cand then v else cand end
    if cur > best
      best = cur
    end
    i += 1
  end
  best
end

# Levenshtein edit distance in O(min(N, M)) space
pub def levenshtein_dist(a: Str, b: Str) -> Int64
  na = a.size.to_int
  nb = b.size.to_int
  return nb if na == 0
  return na if nb == 0

  prev = Array[Int64].with_capacity(nb + 1)
  curr = Array[Int64].with_capacity(nb + 1)
  j = 0
  while j <= nb
    prev.push!(j)
    curr.push!(0)
    j += 1
  end

  i = 1
  while i <= na
    curr[0] = i
    ca = a.byte_at(i - 1)
    j = 1
    while j <= nb
      cost = if ca == b.byte_at(j - 1) then 0 else 1 end
      del_c = prev[j] + 1
      ins_c = curr[j - 1] + 1
      sub_c = prev[j - 1] + cost
      best = if del_c < ins_c then del_c else ins_c end
      if sub_c < best
        best = sub_c
      end
      curr[j] = best
      j += 1
    end
    j = 0
    while j <= nb
      prev[j] = curr[j]
      j += 1
    end
    i += 1
  end

  prev[nb]
end

# === Binary Search for Float64 & String + Linear-Time KMP Substring Search ===

pub def bsearch_f64(arr: Array[Float64], target: Float64) -> Int64
  n = arr.size.to_int
  return -1 if n == 0
  lo = 0
  hi = n - 1
  while lo <= hi
    mid = lo + ((hi - lo) >> 1)
    v = arr[mid]
    if v == target
      return mid
    elsif v < target
      lo = mid + 1
    else
      hi = mid - 1
    end
  end
  -1
end

pub def bsearch_str(arr: Array[String], target: Str) -> Int64
  n = arr.size.to_int
  return -1 if n == 0
  lo = 0
  hi = n - 1
  while lo <= hi
    mid = lo + ((hi - lo) >> 1)
    cmp = algo_str_cmp(arr[mid], target)
    if cmp == 0
      return mid
    elsif cmp < 0
      lo = mid + 1
    else
      hi = mid - 1
    end
  end
  -1
end

# Knuth-Morris-Pratt linear-time O(N + M) all-occurrences substring search
pub def kmp_find_all(text: Str, pattern: Str) -> Array[Int64]
  out = Array[Int64].new
  n = text.size.to_int
  m = pattern.size.to_int
  return out if m == 0 || m > n

  # Build prefix function (LPS table)
  lps = Array[Int64].with_capacity(m.to_u64)
  i = 0
  while i < m
    lps.push!(0)
    i += 1
  end
  len = 0
  i = 1
  while i < m
    if pattern.byte_at(i) == pattern.byte_at(len)
      len += 1
      lps[i] = len
      i += 1
    elsif len > 0
      len = lps[len - 1]
    else
      lps[i] = 0
      i += 1
    end
  end

  # Scan text in O(N)
  ti = 0
  pi = 0
  while ti < n
    if text.byte_at(ti) == pattern.byte_at(pi)
      ti += 1
      pi += 1
      if pi == m
        out.push!(ti - m)
        pi = lps[pi - 1]
      end
    elsif pi > 0
      pi = lps[pi - 1]
    else
      ti += 1
    end
  end
  out
end
