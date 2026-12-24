# Computer Language Benchmarks Game: fannkuch-redux
# Prefix-reversal permutation benchmark, N = 10.

module BenchFannkuch

def fannkuch(n: Int64) -> (Int64, Int64)
  mut perm = Array[Int64].with_capacity(n.to_u64)
  mut perm1 = Array[Int64].with_capacity(n.to_u64)
  mut count = Array[Int64].with_capacity(n.to_u64)

  i = 0
  while i < n
    perm.push!(0)
    perm1.push!(i)
    count.push!(0)
    i += 1
  end

  max_flips = 0
  checksum = 0
  perm_count = 0
  r = n

  while true
    while r != 1
      count[r - 1] = r
      r -= 1
    end

    i = 0
    while i < n
      perm[i] = perm1[i]
      i += 1
    end

    flips = 0
    while perm[0] != 0
      k = perm[0]
      k2 = (k + 1) >> 1
      j = 0
      while j < k2
        tmp = perm[j]
        perm[j] = perm[k - j]
        perm[k - j] = tmp
        j += 1
      end
      flips += 1
    end

    if flips > max_flips
      max_flips = flips
    end
    if perm_count % 2 == 0
      checksum += flips
    else
      checksum -= flips
    end

    while true
      if r == n
        return (checksum, max_flips)
      end
      p0 = perm1[0]
      j = 0
      while j < r
        perm1[j] = perm1[j + 1]
        j += 1
      end
      perm1[r] = p0
      count[r] -= 1
      if count[r] > 0
        break
      end
      r += 1
    end
    perm_count += 1
  end
  (checksum, max_flips)
end

def main
  (checksum, max_flips) = fannkuch(10)
  puts "#{checksum}"
  puts "Pfannkuchen(10) = #{max_flips}"
end
