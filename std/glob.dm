# Demantoid Standard Library — ReDoS-Free Iterative Glob Matcher (O(P*T) worst case, 0 backtracking)
# Supports `*`, `?`, `[abc]`, `[a-z]`, `[!a-z]`, and `**` / `**/` path globs.

module StdGlob

def glob_find_class_end(pattern: Str, start: Int64, plen: Int64) -> Int64
  i = start + 1
  if i < plen && (pattern.byte_at(i) == 33_u8 || pattern.byte_at(i) == 94_u8)
    i += 1
  end
  if i < plen && pattern.byte_at(i) == 93_u8
    i += 1
  end
  while i < plen
    return i if pattern.byte_at(i) == 93_u8
    i += 1
  end
  -1
end

def glob_class_matches?(pattern: Str, start: Int64, close: Int64, ch: UInt8) -> Bool
  i = start + 1
  neg = false
  if i < close && (pattern.byte_at(i) == 33_u8 || pattern.byte_at(i) == 94_u8)
    neg = true
    i += 1
  end

  matched = false
  while i < close
    c = pattern.byte_at(i)
    if i + 2 < close && pattern.byte_at(i + 1) == 45_u8
      hi = pattern.byte_at(i + 2)
      if ch >= c && ch <= hi
        matched = true
      end
      i += 3
    else
      if ch == c
        matched = true
      end
      i += 1
    end
  end

  if neg then !matched else matched end
end

pub def glob_match?(pattern: Str, text: Str) -> Bool
  plen = pattern.size.to_int
  tlen = text.size.to_int

  # Two reusable O(T) DP rows: 100% iterative, O(P*T) worst-case, immune to ReDoS
  dp = Array[UInt8].with_capacity((tlen + 1).to_size)
  nxt = Array[UInt8].with_capacity((tlen + 1).to_size)
  j = 0
  while j <= tlen
    dp.push!(if j == 0 then 1_u8 else 0_u8 end)
    nxt.push!(0_u8)
    j += 1
  end

  pi = 0
  while pi < plen
    pb = pattern.byte_at(pi)

    if pb == 42_u8
      # Check for `**`
      if pi + 1 < plen && pattern.byte_at(pi + 1) == 42_u8
        # Collapse any extra consecutive `*`
        pi += 2
        while pi < plen && pattern.byte_at(pi) == 42_u8
          pi += 1
        end
        if pi < plen && pattern.byte_at(pi) == 47_u8
          # `**/` matches zero or more path segments ending with `/`
          pi += 1
          any_seen = false
          j = 0
          while j <= tlen
            hit = false
            if dp[j] == 1_u8
              hit = true
              any_seen = true
            end
            if any_seen && j > 0 && text.byte_at(j - 1) == 47_u8
              hit = true
            end
            nxt[j] = if hit then 1_u8 else 0_u8 end
            j += 1
          end
        else
          # `**` matches any sequence including `/`
          any_seen = false
          j = 0
          while j <= tlen
            if dp[j] == 1_u8
              any_seen = true
            end
            nxt[j] = if any_seen then 1_u8 else 0_u8 end
            j += 1
          end
        end
      else
        # Single `*` matches 0+ non-`/` bytes
        pi += 1
        run = false
        j = 0
        while j <= tlen
          if j > 0 && text.byte_at(j - 1) == 47_u8
            run = false
          end
          if dp[j] == 1_u8
            run = true
          end
          nxt[j] = if run then 1_u8 else 0_u8 end
          j += 1
        end
      end
    elsif pb == 63_u8
      # `?` matches any single non-`/` byte
      pi += 1
      nxt[0] = 0_u8
      j = 1
      while j <= tlen
        nxt[j] = if dp[j - 1] == 1_u8 && text.byte_at(j - 1) != 47_u8 then 1_u8 else 0_u8 end
        j += 1
      end
    elsif pb == 91_u8
      # Character class `[...]`
      close = glob_find_class_end(pattern, pi, plen)
      if close > pi
        nxt[0] = 0_u8
        j = 1
        while j <= tlen
          ch = text.byte_at(j - 1)
          if dp[j - 1] == 1_u8 && ch != 47_u8 && glob_class_matches?(pattern, pi, close, ch)
            nxt[j] = 1_u8
          else
            nxt[j] = 0_u8
          end
          j += 1
        end
        pi = close + 1
      else
        # Unclosed `[` treated as literal `[`
        pi += 1
        nxt[0] = 0_u8
        j = 1
        while j <= tlen
          nxt[j] = if dp[j - 1] == 1_u8 && text.byte_at(j - 1) == 91_u8 then 1_u8 else 0_u8 end
          j += 1
        end
      end
    else
      # Literal byte
      pi += 1
      nxt[0] = 0_u8
      j = 1
      while j <= tlen
        nxt[j] = if dp[j - 1] == 1_u8 && text.byte_at(j - 1) == pb then 1_u8 else 0_u8 end
        j += 1
      end
    end

    # Copy nxt -> dp
    j = 0
    while j <= tlen
      dp[j] = nxt[j]
      j += 1
    end
  end

  dp[tlen] == 1_u8
end

pub def glob_filter(pattern: Str, items: Array[String]) -> Array[String]
  out = Array[String].new
  n = items.size.to_int
  i = 0
  while i < n
    if glob_match?(pattern, items[i])
      out.push!(items[i].to_string)
    end
    i += 1
  end
  out
end
