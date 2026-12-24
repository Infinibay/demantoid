# Benchmark: Substring Search (Boyer-Moore-Horspool) + ASCII Lowercase & Word Count
# Generates a 10 MiB deterministic ASCII text buffer, lowercases it in place while
# counting words and computing a checksum, then runs BMH search for 4 patterns.

module BenchStrSearch

def bmh_count(text: Array[UInt8], n: Int64, pat: StrView) -> Int64
  m = pat.len
  if m <= 0 || m > n
    return 0
  end
  mut skip = Array[Int64].with_capacity(256_u64)
  i = 0
  while i < 256
    skip.push!(m)
    i += 1
  end
  i = 0
  while i < m - 1
    skip[pat[i].to_i64] = m - 1 - i
    i += 1
  end

  count = 0
  pos = 0
  last = m - 1
  limit = n - m
  while pos <= limit
    j = last
    while j >= 0 && text[pos + j] == pat[j]
      j -= 1
    end
    if j < 0
      count += 1
      pos += 1
    else
      pos += skip[text[pos + last].to_i64]
    end
  end
  count
end

def main
  n = 10 * 1024 * 1024
  mut buf = Array[UInt8].with_capacity(n.to_u64)

  vocab = "TheQuickBrownFoxJumpsOverLazyDogDemantoidCompilerFastNativeLLVMNeedleHaystackBench"
  offsets = [0, 3, 8, 13, 16, 21, 25, 29, 32, 41, 49, 53, 59, 63, 69, 77]
  lengths = [3, 5, 5, 3, 5, 4, 4, 3, 9, 8, 4, 6, 4, 6, 8, 5]

  state: UInt64 = 0x123456789ABCDEF0_u64
  pos = 0
  widx = 0
  while pos < n
    state = state * 6364136223846793005_u64 + 1442695040888963407_u64
    w = ((state >> 32_u64) & 15_u64).to_i64
    off = offsets[w]
    wlen = lengths[w]
    k = 0
    while k < wlen && pos < n
      buf.push!(vocab[off + k])
      pos += 1
      k += 1
    end
    if pos < n
      if (widx & 7) == 7
        buf.push!(10_u8)
      else
        buf.push!(32_u8)
      end
      pos += 1
    end
    widx += 1
  end

  word_count = 0
  in_word = 0
  checksum: UInt64 = 0_u64
  i = 0
  while i < n
    b = buf[i]
    if b >= 65_u8 && b <= 90_u8
      b = b + 32_u8
      buf[i] = b
    end
    if b > 32_u8
      if in_word == 0
        word_count += 1
        in_word = 1
      end
    else
      in_word = 0
    end
    checksum = checksum * 31_u64 + b.to_u64
    i += 1
  end

  matches = 0
  rep = 0
  while rep < 3
    matches += bmh_count(buf, n, "demantoid")
    matches += bmh_count(buf, n, "needle")
    matches += bmh_count(buf, n, "quick brown")
    matches += bmh_count(buf, n, "fox jumps")
    rep += 1
  end

  puts "#{matches} #{word_count} #{checksum}"
end
