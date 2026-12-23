# Demantoid Standard Library — Generic Sorting, Binary Search & DP Algorithms

module StdColAlgo

import std.prelude

# ============================================================
# Verified Search, Partition & DP Kernels (Formally Verified)
# ============================================================

pub verified total def bsearch_midpoint(lo: Int64, hi: Int64) -> res: Int64
  requires lo >= 0 && lo <= hi
  ensures  res >= lo && res <= hi && (lo < hi ==> res < hi)

  lo + (hi - lo) / 2
end

pub verified total def merge_end(start: Int64, width: Int64, n: Int64) -> res: Int64
  requires start >= 0 && width >= 0 && start <= n && n <= 1000000000 && width <= 1000000000
  ensures  res >= start && res <= n && res <= start + width

  if start + width < n
    start + width
  else
    n
  end
end

pub verified total def min3_i64(a: Int64, b: Int64, c: Int64) -> res: Int64
  ensures res <= a && res <= b && res <= c && (res == a || res == b || res == c)

  ab = if a < b then a else b end
  if c < ab
    c
  else
    ab
  end
end

# ============================================================
# Generic In-Place Iterative Hoare Quicksort (Zero Heap Allocs)
# ============================================================

def insertion_sort_range![T: Comparable](mut arr: Array[T], lo: Int64, hi: Int64)
  i = lo + 1
  while i <= hi
    key = arr[i]
    j = i - 1
    while j >= lo
      v = arr[j]
      break if v.compare(key) <= 0
      arr[j + 1] = v
      j -= 1
    end
    arr[j + 1] = key
    i += 1
  end
end

def sift_down_range![T: Comparable](mut arr: Array[T], lo: Int64, start: Int64, count: Int64)
  root = start
  while root * 2 + 1 < count
    child = root * 2 + 1
    swap_idx = root
    if arr[lo + swap_idx].compare(arr[lo + child]) < 0
      swap_idx = child
    end
    if child + 1 < count && arr[lo + swap_idx].compare(arr[lo + child + 1]) < 0
      swap_idx = child + 1
    end
    break if swap_idx == root
    tmp = arr[lo + root]
    arr[lo + root] = arr[lo + swap_idx]
    arr[lo + swap_idx] = tmp
    root = swap_idx
  end
end

def heapsort_range![T: Comparable](mut arr: Array[T], lo: Int64, hi: Int64)
  count = hi - lo + 1
  return if count <= 1
  start = (count - 2) / 2
  while start >= 0
    sift_down_range!(mut arr, lo, start, count)
    break if start == 0
    start -= 1
  end
  end_idx = count - 1
  while end_idx > 0
    tmp = arr[lo + end_idx]
    arr[lo + end_idx] = arr[lo]
    arr[lo] = tmp
    sift_down_range!(mut arr, lo, 0, end_idx)
    end_idx -= 1
  end
end

pub def sort![T: Comparable](mut arr: Array[T])
  n = arr.size.to_int
  return if n <= 1
  if n <= 16
    insertion_sort_range!(mut arr, 0, n - 1)
    return
  end

  # Introsort depth budget: 2 * floor(log2(n)) guarantees O(n log n) worst-case
  max_depth = 0
  tmp_n = n
  while tmp_n > 1
    tmp_n = tmp_n / 2
    max_depth += 2
  end

  # Fixed stack of (lo, hi, depth) triples: always push larger partition first, so depth <= 64
  stack_lo: FixedArray[Int64, 64] = FixedArray.filled(0)
  stack_hi: FixedArray[Int64, 64] = FixedArray.filled(0)
  stack_depth: FixedArray[Int64, 64] = FixedArray.filled(0)
  sp = 0
  lo = 0
  hi = n - 1
  depth = max_depth

  while true
    while hi - lo > 16
      if depth <= 0
        heapsort_range!(mut arr, lo, hi)
        hi = lo
        break
      end
      depth -= 1

      mid = bsearch_midpoint(lo, hi)
      # Median-of-3: sort arr[lo], arr[mid], arr[hi]
      if arr[mid].compare(arr[lo]) < 0
        tmp = arr[lo]
        arr[lo] = arr[mid]
        arr[mid] = tmp
      end
      if arr[hi].compare(arr[lo]) < 0
        tmp = arr[lo]
        arr[lo] = arr[hi]
        arr[hi] = tmp
      end
      if arr[hi].compare(arr[mid]) < 0
        tmp = arr[mid]
        arr[mid] = arr[hi]
        arr[hi] = tmp
      end

      pivot = arr[mid]
      i = lo - 1
      j = hi + 1
      while true
        i += 1
        while arr[i].compare(pivot) < 0
          i += 1
        end
        j -= 1
        while arr[j].compare(pivot) > 0
          j -= 1
        end
        break if i >= j
        tmp = arr[i]
        arr[i] = arr[j]
        arr[j] = tmp
      end

      left_len = j - lo + 1
      right_len = hi - j
      if left_len > right_len
        if j > lo
          if sp < 64
            stack_lo[sp] = lo
            stack_hi[sp] = j
            stack_depth[sp] = depth
            sp += 1
          else
            heapsort_range!(mut arr, lo, j)
          end
        end
        lo = j + 1
      else
        if j + 1 < hi
          if sp < 64
            stack_lo[sp] = j + 1
            stack_hi[sp] = hi
            stack_depth[sp] = depth
            sp += 1
          else
            heapsort_range!(mut arr, j + 1, hi)
          end
        end
        hi = j
      end
    end

    if hi > lo
      insertion_sort_range!(mut arr, lo, hi)
    end

    break if sp == 0
    sp -= 1
    lo = stack_lo[sp]
    hi = stack_hi[sp]
    depth = stack_depth[sp]
  end
end

pub def sorted?[T: Comparable](arr: Array[T]) -> Bool
  n = arr.size.to_int
  i = 1
  while i < n
    return false if arr[i - 1].compare(arr[i]) > 0
    i += 1
  end
  true
end

# ============================================================
# Generic Binary Search, Bounds & In-Place Array Mutations
# ============================================================

pub def binary_search[T: Comparable](arr: Array[T], target: T) -> Option[Int64]
  n = arr.size.to_int
  return None if n == 0
  lo = 0
  hi = n - 1
  while lo <= hi
    mid = bsearch_midpoint(lo, hi)
    cmp = arr[mid].compare(target)
    if cmp == 0
      return Some(mid)
    elsif cmp < 0
      lo = mid + 1
    else
      hi = mid - 1
    end
  end
  None
end

pub def lower_bound[T: Comparable](arr: Array[T], target: T) -> Int64
  lo = 0
  hi = arr.size.to_int
  while lo < hi
    mid = bsearch_midpoint(lo, hi)
    if arr[mid].compare(target) < 0
      lo = mid + 1
    else
      hi = mid
    end
  end
  lo
end

pub def upper_bound[T: Comparable](arr: Array[T], target: T) -> Int64
  lo = 0
  hi = arr.size.to_int
  while lo < hi
    mid = bsearch_midpoint(lo, hi)
    if arr[mid].compare(target) <= 0
      lo = mid + 1
    else
      hi = mid
    end
  end
  lo
end

pub def reverse![T](mut arr: Array[T])
  n = arr.size.to_int
  l = 0
  r = n - 1
  while l < r
    tmp = arr[l]
    arr[l] = arr[r]
    arr[r] = tmp
    l += 1
    r -= 1
  end
end

# Removes consecutive duplicate elements in-place (like Rust Vec::dedup)
pub def dedup![T: Equatable](mut arr: Array[T])
  n = arr.size.to_int
  return if n <= 1
  write_idx = 1
  read_idx = 1
  while read_idx < n
    if !arr[read_idx].equals?(arr[write_idx - 1])
      if write_idx != read_idx
        arr[write_idx] = arr[read_idx]
      end
      write_idx += 1
    end
    read_idx += 1
  end
  while arr.size.to_int > write_idx
    arr.pop!
  end
end

# ============================================================
# Dynamic Programming: Kadane (Float64) & Levenshtein Distance
# ============================================================

pub def kadane_f64(arr: Array[Float64]) -> Float64
  n = arr.size.to_int
  return 0.0 if n == 0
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

pub def levenshtein(a: Str, b: Str) -> Int64
  na = a.size.to_int
  nb = b.size.to_int
  return nb if na == 0
  return na if nb == 0

  prev = Array[Int64].with_capacity((nb + 1).to_u64)
  curr = Array[Int64].with_capacity((nb + 1).to_u64)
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
      curr[j] = min3_i64(del_c, ins_c, sub_c)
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
