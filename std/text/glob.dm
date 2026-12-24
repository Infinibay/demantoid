# Demantoid Standard Library — ReDoS-Free Iterative Glob Matcher (O(P*T) worst case, 0 backtracking)
# Supports `*`, `?`, `[abc]`, `[a-z]`, `[!a-z]`, and `**` / `**/` path globs.

module StdTextGlob

# ============================================================
# Formally Verified Glob Character-Range & Step Kernels
# ============================================================

pub verified total def glob_in_char_range?(ch: UInt8, lo: UInt8, hi: UInt8) -> res: Bool
  ensures lo > hi ==> res == false
  ensures lo <= hi ==> res == (ch >= lo && ch <= hi)

  lo <= hi && ch >= lo && ch <= hi
end

pub verified total def glob_next_pos(pos: Int64, len: Int64) -> res: Int64
  requires pos >= 0 && pos < len
  ensures  res == pos + 1 && res <= len

  pos + 1
end

#[cfg(windows)]
def norm_sep(b: UInt8) -> UInt8
  if b == 92_u8 then 47_u8 else b end
end

#[cfg(not(windows))]
def norm_sep(b: UInt8) -> UInt8
  b
end

def find_class_end(pattern: StrView, start: Int64, plen: Int64) -> Int64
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

def class_matches?(pattern: StrView, start: Int64, close: Int64, ch: UInt8) -> Bool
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

pub def match?(pattern: StrView, text: StrView) -> Bool
  plen = pattern.size
  tlen = text.size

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
    pb = norm_sep(pattern.byte_at(pi))

    if pb == 42_u8
      # Check for `**`
      if pi + 1 < plen && pattern.byte_at(pi + 1) == 42_u8
        # Collapse any extra consecutive `*`
        pi += 2
        while pi < plen && pattern.byte_at(pi) == 42_u8
          pi += 1
        end
        if pi < plen && norm_sep(pattern.byte_at(pi)) == 47_u8
          # `**/` matches zero or more path segments ending with `/` (or `\` on Windows)
          pi += 1
          any_seen = false
          j = 0
          while j <= tlen
            hit = false
            if dp[j] == 1_u8
              hit = true
              any_seen = true
            end
            if any_seen && j > 0 && norm_sep(text.byte_at(j - 1)) == 47_u8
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
        # Single `*` matches 0+ non-separator bytes
        pi += 1
        run = false
        j = 0
        while j <= tlen
          if j > 0 && norm_sep(text.byte_at(j - 1)) == 47_u8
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
      # `?` matches any single non-separator byte
      pi += 1
      nxt[0] = 0_u8
      j = 1
      while j <= tlen
        nxt[j] = if dp[j - 1] == 1_u8 && norm_sep(text.byte_at(j - 1)) != 47_u8 then 1_u8 else 0_u8 end
        j += 1
      end
    elsif pb == 91_u8
      # Character class `[...]`
      close = find_class_end(pattern, pi, plen)
      if close > pi
        nxt[0] = 0_u8
        j = 1
        while j <= tlen
          ch = norm_sep(text.byte_at(j - 1))
          if dp[j - 1] == 1_u8 && ch != 47_u8 && class_matches?(pattern, pi, close, ch)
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
          nxt[j] = if dp[j - 1] == 1_u8 && norm_sep(text.byte_at(j - 1)) == 91_u8 then 1_u8 else 0_u8 end
          j += 1
        end
      end
    else
      # Literal byte
      pi += 1
      nxt[0] = 0_u8
      j = 1
      while j <= tlen
        nxt[j] = if dp[j - 1] == 1_u8 && norm_sep(text.byte_at(j - 1)) == pb then 1_u8 else 0_u8 end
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

pub def filter(pattern: StrView, items: Array[String]) -> Array[String]
  out = Array[String].new
  n = items.size.to_int
  i = 0
  while i < n
    if match?(pattern, items[i])
      out.push!(items[i].clone)
    end
    i += 1
  end
  out
end
