# Deterministic Lexer/Tokenizer FSM Benchmark (20 MiB generated ASCII source)

module BenchStateMachine

const TOK_IDENT: UInt64 = 1_u64
const TOK_NUM: UInt64 = 2_u64
const TOK_STR: UInt64 = 3_u64
const TOK_OP: UInt64 = 4_u64
const TOK_PUNCT: UInt64 = 5_u64
const TOK_COMM: UInt64 = 6_u64

def is_alpha?(c: UInt8) -> Bool
  (c >= 97_u8 && c <= 122_u8) || (c >= 65_u8 && c <= 90_u8) || c == 95_u8
end

def is_digit?(c: UInt8) -> Bool
  c >= 48_u8 && c <= 57_u8
end

def is_alnum?(c: UInt8) -> Bool
  is_alpha?(c) || is_digit?(c)
end

def fnv_mix(h: UInt64, v: UInt64) -> UInt64
  (h ^ v) * 1099511628211_u64
end

def main
  total_len = 20 * 1024 * 1024
  snippet = "fn compute_hash(seed: u64, count: i64) -> u64 {\n  // compute deterministic checksum over items\n  let mut acc = 14695981039346656037;\n  let msg = \"hello \\\"world\\\" 12345\";\n  while count >= 0 && acc != 0 {\n    acc += (seed * 31) - 7;\n    count -= 1;\n  }\n  return acc;\n}\n"
  snip_len = snippet.byte_len

  mut buf = Array[UInt8].with_capacity(total_len.to_u64)
  pos = 0
  block = 0
  while pos < total_len
    copy_len = total_len - pos
    if copy_len > snip_len
      copy_len = snip_len
    end
    j = 0
    while j < copy_len
      buf.push!(snippet[j])
      j += 1
    end
    if copy_len == snip_len
      buf[pos + 110] = (48 + (block % 10)).to_u8
    end
    pos += copy_len
    block += 1
  end

  tok_count: UInt64 = 0_u64
  hash: UInt64 = 14695981039346656037_u64

  i = 0
  while i < total_len
    c = buf[i]
    if c == 32_u8 || c == 9_u8 || c == 10_u8 || c == 13_u8
      i += 1
      next
    end
    start = i
    kind: UInt64 = TOK_PUNCT
    if is_alpha?(c)
      i += 1
      while i < total_len && is_alnum?(buf[i])
        i += 1
      end
      kind = TOK_IDENT
    elsif is_digit?(c)
      i += 1
      while i < total_len && is_digit?(buf[i])
        i += 1
      end
      kind = TOK_NUM
    elsif c == 34_u8
      i += 1
      while i < total_len
        sc = buf[i]
        if sc == 92_u8 && i + 1 < total_len
          i += 2
        elsif sc == 34_u8
          i += 1
          break
        else
          i += 1
        end
      end
      kind = TOK_STR
    elsif c == 47_u8 && i + 1 < total_len && buf[i + 1] == 47_u8
      i += 2
      while i < total_len && buf[i] != 10_u8
        i += 1
      end
      kind = TOK_COMM
    elsif c == 61_u8 || c == 33_u8 || c == 60_u8 || c == 62_u8 || c == 43_u8 || c == 45_u8 || c == 42_u8 || c == 47_u8 || c == 38_u8 || c == 124_u8
      i += 1
      if i < total_len
        n = buf[i]
        if n == 61_u8 || (c == 45_u8 && n == 62_u8) || (c == 38_u8 && n == 38_u8) || (c == 124_u8 && n == 124_u8)
          i += 1
        end
      end
      kind = TOK_OP
    else
      i += 1
      kind = TOK_PUNCT
    end

    tlen = (i - start).to_u64
    tok_count += 1_u64
    hash = fnv_mix(hash, (kind << 16_u64) | tlen)
  end

  puts "#{tok_count} #{hash}"
end
