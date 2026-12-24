# Classic Algorithm Benchmark: In-Place Quicksort (2,000,000 Int64s)
# Hoare partition with tail-recursion elimination.

module BenchQuicksort

def quicksort!(mut a: Array[Int64], lo_in: Int64, hi_in: Int64)
  lo = lo_in
  hi = hi_in
  while lo < hi
    mid = lo + ((hi - lo) >> 1)
    pivot = a[mid]
    i = lo
    j = hi
    while i <= j
      while a[i] < pivot
        i += 1
      end
      while a[j] > pivot
        j -= 1
      end
      if i <= j
        tmp = a[i]
        a[i] = a[j]
        a[j] = tmp
        i += 1
        j -= 1
      end
    end
    if j - lo < hi - i
      if lo < j
        quicksort!(mut a, lo, j)
      end
      lo = i
    else
      if i < hi
        quicksort!(mut a, i, hi)
      end
      hi = j
    end
  end
end

def main
  n = 2_000_000
  mut arr = Array[Int64].with_capacity(n.to_u64)
  state: UInt64 = 0x123456789ABCDEF0_u64
  i = 0
  while i < n
    state = state * 6364136223846793005_u64 + 1442695040888963407_u64
    arr.push!((state >> 1_u64).to_i64)
    i += 1
  end

  quicksort!(mut arr, 0, n - 1)

  ok = 1
  i = 1
  while i < n
    if arr[i - 1] > arr[i]
      ok = 0
      break
    end
    i += 1
  end

  puts "#{ok} #{arr[0]} #{arr[n / 2]} #{arr[n - 1]}"
end
