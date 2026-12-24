# Classic Algorithm Benchmark: Iterative Bottom-Up Mergesort (2,000,000 Int64s)
# Ping-pong merge passes between primary array and auxiliary buffer.

module BenchMergesort

def merge_pass!(src: Array[Int64], mut dst: Array[Int64], n: Int64, width: Int64)
  left = 0
  step = width * 2
  while left < n
    mid = left + width
    if mid > n
      mid = n
    end
    right = left + step
    if right > n
      right = n
    end

    i = left
    j = mid
    k = left
    while i < mid && j < right
      if src[i] <= src[j]
        dst[k] = src[i]
        i += 1
      else
        dst[k] = src[j]
        j += 1
      end
      k += 1
    end
    while i < mid
      dst[k] = src[i]
      i += 1
      k += 1
    end
    while j < right
      dst[k] = src[j]
      j += 1
      k += 1
    end
    left += step
  end
end

def main
  n = 2_000_000
  mut arr = Array[Int64].with_capacity(n.to_u64)
  mut aux = Array[Int64].with_capacity(n.to_u64)
  state: UInt64 = 0x123456789ABCDEF0_u64
  i = 0
  while i < n
    state = state * 6364136223846793005_u64 + 1442695040888963407_u64
    arr.push!((state >> 1_u64).to_i64)
    aux.push!(0)
    i += 1
  end

  from_arr = true
  width = 1
  while width < n
    if from_arr
      merge_pass!(arr, mut aux, n, width)
    else
      merge_pass!(aux, mut arr, n, width)
    end
    from_arr = !from_arr
    width = width * 2
  end
  if !from_arr
    i = 0
    while i < n
      arr[i] = aux[i]
      i += 1
    end
  end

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
